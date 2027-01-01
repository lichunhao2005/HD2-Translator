use image::{Rgb,RgbImage,imageops::crop_imm};
use std::sync::OnceLock;

const COLORS:[[u8;3];8]=[[255,255,240],[222,206,151],[221,138,126],[217,142,128],[149,185,130],[125,206,225],[134,207,220],[149,223,232]];
// 代码/summon_equipment_window.py 的 HUD 配色与早期样本不同，保留两套标定。
const HUD_COLORS:[[u8;3];9]=[[255,255,240],[204,182,111],[215,103,89],[211,107,91],[110,155,89],[83,184,211],[92,185,206],[107,201,218],[116,206,225]];
fn near(a:[u8;3],b:[u8;3],d:u8)->bool{a.into_iter().zip(b).all(|(x,y)|x.abs_diff(y)<=d)}

// 诊断开关：HD2_VISION_DEBUG 非空且不为 "0" 时，把定位、行划分、方向识别窗口打到 stderr；默认关闭。
pub fn debug_enabled()->bool{
    static FLAG:OnceLock<bool>=OnceLock::new();
    *FLAG.get_or_init(||std::env::var("HD2_VISION_DEBUG").is_ok_and(|v|!v.is_empty() && v!="0"))
}

// 战备列表左上角的金色边框：新版 UI 截图经有损压缩后 RGB 与原标定偏差较大，改看色相 34°–58°、最大最小分量差 40–130、最亮分量 ≥140。
fn gold(p:[u8;3])->bool{
    let [r,g,b]=p.map(f64::from);let (max,min)=(r.max(g).max(b),r.min(g).min(b));let d=max-min;
    if !(40. ..=130.).contains(&d) || max<140.{return false}
    let h=if max==r{60.*(g-b)/d}else if max==g{60.*(b-r)/d+120.}else{60.*(r-g)/d+240.};
    (34. ..=58.).contains(&h.rem_euclid(360.))
}

// 最小二乘拟合 t = a + p*k。
fn fit_line(pts:&[(i64,i64)])->(f64,f64){
    let n=pts.len() as f64;if n<2.{return (pts.first().map_or(0.,|q|q.1 as f64),48.)}
    let kb=pts.iter().map(|q|q.0 as f64).sum::<f64>()/n;let yb=pts.iter().map(|q|q.1 as f64).sum::<f64>()/n;
    let den:f64=pts.iter().map(|q|(q.0 as f64-kb).powi(2)).sum();
    let p=if den>0.{pts.iter().map(|q|(q.0 as f64-kb)*(q.1 as f64-yb)).sum::<f64>()/den}else{0.};
    (yb-p*kb,p)
}

// ===== 方案一·CD 缓存修复（A）：横带链选择 =====
// 在已合并的横带里选“相邻中心距依次在 [lo_gap, hi_gap] 内、横带数量最多”的链（动态规划）。
// 链长相同时起点取更早的横带，同一横带之后优先接更早的下一带（与旧贪心在无假带时结果一致）。
// 为什么不再用贪心：图标内部的横向亮线（如新星图标里的步枪横线）会形成“假横带”，贪心只要它与上一带间距够大就收下，
// 收下后真边界带因间距小于 lo_gap 被跳过、再下一带因间距超过 hi_gap 触发 break，末行连同行一起丢失（同一画面 8 行/7 行来回翻）。
fn chain_bands(bands:&[(usize,usize)],lo_gap:f64,hi_gap:f64)->Vec<(usize,usize)>{
    let n=bands.len();
    if n==0{return vec![]}
    let center=|b:(usize,usize)|(b.0+b.1) as f64/2.;
    // len[i]=从横带 i 出发最多能收下多少带（含 i），next[i]=下一带下标。
    let mut len=vec![1usize;n];let mut next:Vec<Option<usize>>=vec![None;n];
    for i in (0..n).rev(){
        for j in i+1..n{
            let gap=center(bands[j])-center(bands[i]);
            if gap<lo_gap{continue}
            if gap>hi_gap{break}
            if len[j]+1>len[i]{len[i]=len[j]+1;next[i]=Some(j);}
        }
    }
    let mut start=0usize;
    for i in 1..n{if len[i]>len[start]{start=i}}
    let mut out=Vec::with_capacity(len[start]);let mut cur=Some(start);
    while let Some(i)=cur{out.push(bands[i]);cur=next[i];}
    out
}

// 旧贪心（保留备查，不再作为主路径）：第一带直接收下，其后中心距在 [lo_gap, hi_gap] 的依次收下，小于 lo_gap 跳过，大于 hi_gap 立即结束。
#[allow(dead_code)]
fn chain_bands_greedy(bands:&[(usize,usize)],lo_gap:f64,hi_gap:f64)->Vec<(usize,usize)>{
    let center=|b:(usize,usize)|(b.0+b.1) as f64/2.;
    let mut acc:Vec<(usize,usize)>=vec![];
    for &b in bands{
        if acc.is_empty(){acc.push(b);continue}
        let gap=center(b)-center(*acc.last().unwrap());
        if gap<lo_gap{continue}
        if gap>hi_gap{break}
        acc.push(b);
    }
    acc
}

// 直接按图标列找行：在 [x..x+side] 上逐行算边缘分 score=边缘像素占比（|gy|>30 或 |gx|>30），
// 高分行连成 run、相距 ≤max(1,0.2*side) 的 run 并成横带；再用 chain_bands 在横带里选中心距依次在 [0.8*side, 1.5*side] 内、带数最多的链
//（旧贪心逐带收下改为 chain_bands_greedy 保留；CD 缓存修复（A）：图标内部假横带不再挤掉真边界带和末行）。
// 每个横带是一行图标的上/下边框带；先以“上一行底边带末端”拟合等距行顶，再用行间整行平坦(亮度极差≤28)的背景段精修，
// 最后把偏离拟合线超过 max(4,0.12*side) 的离群行拉回直线。旧公式用 span/count 均分，新版 UI 行距 46.3px 时会把 8 行算成 7 行，故改为直接数行。
// 返回空表示没找到足够行（<4 条横带），由调用方回退旧公式。
fn detect_rows(img:&RgbImage,x:u32,y:u32,side:u32)->Vec<(u32,u32)>{
    let (w,h)=(img.width() as usize,img.height() as usize);
    let (x,y)=(x as usize,y as usize);
    if w<4 || h<6 || x>=w{return vec![]}
    let (xs,xe)=(x,(x+side as usize).min(w-1));
    let lum:Vec<i32>=img.pixels().map(|p|{let [r,g,b]=p.0.map(i32::from);(r*299+g*587+b*114+500)/1000}).collect();
    let cols=(xe-xs+1) as f32;
    let mut score=vec![0f32;h];
    for yy in 1..h-1{
        let mut n=0usize;
        for xx in xs..=xe{
            let gy=(lum[(yy+1)*w+xx]-lum[(yy-1)*w+xx]).abs();
            let gx=if xx==0 || xx+1>=w{0}else{(lum[yy*w+xx+1]-lum[yy*w+xx-1]).abs()};
            if gy>30 || gx>30{n+=1;}
        }
        score[yy]=n as f32/cols;
    }
    // 0.85 而非 0.90：双线性放大到 2160p 的旧样本第 0 行上边框边缘分只有 0.87–0.89。
    const FRAC:f32=0.85;
    let start=y.saturating_sub(4);
    let mut runs:Vec<(usize,usize)>=vec![];let mut cur:Option<(usize,usize)>=None;
    for yy in start..h{
        if score[yy]<FRAC{continue}
        cur=Some(match cur{
            None=>(yy,yy),
            Some((a,b)) if yy-b<=3=>(a,yy),
            Some(r)=>{runs.push(r);(yy,yy)}
        });
    }
    if let Some(r)=cur{runs.push(r);}
    let Some(&first)=runs.first() else{return vec![]};
    let merge=((side as f64*0.2) as usize).max(1);
    let mut bands:Vec<(usize,usize)>=vec![first];
    for &(a,b) in runs.iter().skip(1){
        if bands.last().is_some_and(|l|a<=l.1+merge){bands.last_mut().unwrap().1=b;}else{bands.push((a,b));}
    }
    let lo_gap=((side as f64)*0.8) as i64 as f64;let hi_gap=((side as f64)*1.5) as i64 as f64;
    // 方案一·CD 缓存修复（A）：由贪心改为“带数最多的合法链”；末行底边带只作为链尾的额外一带（count=链长-1），不会因间距超过 hi_gap 提前 break 丢末行。
    let acc=chain_bands(&bands,lo_gap,hi_gap);
    if acc.len()<4{return vec![]}
    let count=acc.len()-1;
    let ends:Vec<i64>=acc[..count].iter().map(|b|b.1 as i64).collect();
    let all:Vec<(i64,i64)>=(0..count).map(|k|(k as i64,ends[k])).collect();
    let (mut a0,mut p)=fit_line(&all);
    let mut tops:Vec<i64>=(0..count).map(|k|(a0+p*k as f64).round() as i64).collect();
    // 行间背景段：上一行底边带末端之后 0.3*side 内，整行亮度极差 ≤28 且连续 ≥2 行的第一段；其下一行即下一行行顶。
    // 图标内部也可能有暗行，但左右边框列仍亮，整行极差不会 ≤28。
    let flat:Vec<bool>=(0..h).map(|yy|{let row=&lum[yy*w+xs..=yy*w+xe];row.iter().max().unwrap()-row.iter().min().unwrap()<=28}).collect();
    for k in 1..count{
        let a=(ends[k-1]+1).max(0) as usize;
        let b=(ends[k-1]+((side as f64)*0.3) as i64).min(h as i64-1);
        if a>b as usize{continue}
        let (mut run,mut found)=(None,None);
        for yy in a..=b as usize{
            if flat[yy] && run.is_none(){run=Some(yy);}
            if let Some(s)=run{
                if !flat[yy] || yy==b as usize{
                    let e=if flat[yy]{yy}else{yy-1};
                    run=None;
                    if e+1-s>=2{found=Some(e);break}
                }
            }
        }
        if let Some(g1)=found{
            if ((g1 as i64+1)-tops[k]).abs()<=((side as f64*0.35) as i64).max(4){tops[k]=g1 as i64+1;}
        }
    }
    // 离群行修正（2 轮）：用贴近拟合线的行重拟合，把偏差超过 max(4,0.12*side) 的行拉回直线。
    let tol=(side as f64*0.12).max(4.);
    for _ in 0..2{
        let pts:Vec<(i64,i64)>=(0..count).filter(|&k|(tops[k] as f64-(a0+p*k as f64)).abs()<=tol).map(|k|(k as i64,tops[k])).collect();
        if pts.len()>=2{
            (a0,p)=fit_line(&pts);
            for k in 0..count{
                let pred=(a0+p*k as f64).round() as i64;
                if (tops[k]-pred).abs() as f64>tol{tops[k]=pred;}
            }
        }
    }
    let pitch=p.round() as i64;
    let mut rows=Vec::new();
    for k in 0..count{
        let t=tops[k];let bottom=if k+1<count{tops[k+1]-1}else{(h as i64-1).min(t+pitch-1)};
        if bottom>=t && t>=0 && (t as usize)<h{rows.push((t as u32,bottom as u32));}
    }
    rows
}

// rows 为空表示旧公式回退路径（span/count 均分）；非空时 rows[i]=(行顶,行底) 均含端点，count==rows.len()。
#[derive(Clone)]
pub struct List {x:u32,y:u32,side:u32,span:u32,pub count:u32,rows:Vec<(u32,u32)>}
impl List{
    pub fn find(img:&RgbImage)->Option<Self>{
        let (w,h)=img.dimensions();
        // 沿对角线扫描找列表左上角金色像素，再数下一行向右的连续金色像素（减 1）得到 side。
        // 1080p 留存图的左上角在第 31 条对角线上，等比放大到 4K 后在第 64 条；用截图高度扩大搜索区。
        let found=(||{
            let limit=w.min(h).min((h/8).clamp(51,128));
            (0..limit).find_map(|n|(0..=n).find_map(|j|{
                if !gold(img.get_pixel(n-j,j).0){return None}
                let (x,y)=(n-j+1,j+1);
                let side=(0..100u32).take_while(|&i|img.get_pixel_checked(x+i,y).is_some_and(|p|gold(p.0))).count().saturating_sub(1) as u32;
                (side>=20).then_some((x,y,side))
            }))
        })();
        let Some((x,y,side))=found else{
            if debug_enabled(){eprintln!("vision::find none ({}x{})",w,h);}
            return None;
        };
        let rows=detect_rows(img,x,y,side);
        if !rows.is_empty(){
            let pitch=if rows.len()>1{(rows[rows.len()-1].0-rows[0].0) as f64/(rows.len()-1) as f64}else{0.};
            if debug_enabled(){eprintln!("vision::find x={x} y={y} side={side} rows={} pitch={pitch:.2} tops={:?} legacy=false",rows.len(),rows.iter().map(|r|r.0).collect::<Vec<_>>());}
            return Some(Self{x,y,side,span:0,count:rows.len() as u32,rows});
        }
        // 行检测失败（例如不是战备列表的画面）时回退旧公式，保持原行为。
        let colored=|v|COLORS.iter().any(|&c|near(img[(x,v)].0,c,20)) || HUD_COLORS.iter().any(|&c|near(img[(x,v)].0,c,5)) || [[210,190,123],[224,118,104],[105,195,219],[122,164,101]].iter().any(|&c|near(img[(x,v)].0,c,9));
        let mut bottom=(y..h).rev().step_by((side/3) as usize).find(|&v|colored(v))?;
        for v in bottom+1..h{if colored(v){bottom=v}else if v-bottom>=2{break}}
        let span=bottom-y+2*(side as f64*0.105) as u32;
        let count=((span as f64+0.21*side as f64)/(1.21*side as f64)-0.3).round() as u32;
        if debug_enabled(){eprintln!("vision::find x={x} y={y} side={side} rows=0 pitch=0 legacy=true count={count} span={span}");}
        (count>2).then_some(Self{x,y,side,span,count,rows:vec![]})
    }
    pub fn icons(&self,img:&RgbImage)->Vec<RgbImage>{
        let pad=2*(self.side as f64*0.105) as i32;let size=self.side+2*pad as u32;
        if self.rows.is_empty(){
            return (0..self.count).map(|i|RgbImage::from_fn(size,size,|x,y|{
                let x=self.x as i32+x as i32-pad;let y=(self.y+i*(self.span/self.count+1)+y) as i32-pad;
                img.get_pixel_checked(x as u32,y as u32).copied().unwrap_or(Rgb([0;3]))
            })).collect()
        }
        // 每行按检测到的 (top,bottom) 做方形裁剪：边长取图标尺寸与行高的较小值（不跨进相邻行），水平以图标列居中并夹在画面内。
        let (w,h)=img.dimensions();
        self.rows.iter().filter_map(|&(top,bottom)|{
            let cw=size.min(bottom-top+1).min(w);
            if cw==0 || top>=h{return None}
            let x0=(self.x as i64+self.side as i64/2-cw as i64/2).clamp(0,(w-cw) as i64) as u32;
            Some(RgbImage::from_fn(cw,cw,|dx,dy|img.get_pixel_checked(x0+dx,top+dy).copied().unwrap_or(Rgb([0;3]))))
        }).collect()
    }
    pub fn sequence(&self,img:&RgbImage,i:usize,screen_h:i32)->Option<Vec<usize>>{
        let side=self.side as f64;
        if i>=self.count as usize{return None}
        let (x,y,end)=if self.rows.is_empty(){
            let x=(self.x as f64+1.4*side).round() as u32;
            let y=self.y as f64+(self.span as f64+0.2*side)*i as f64/self.count as f64+0.4*side;
            let end=(y+0.7*side).round() as u32;(x,y.round() as u32,end as i64)
        }else{
            // 新版 UI：箭头亮带位于行顶+0.6*side..+1.02*side，窗口取 [行顶+0.4*side, min(行顶+round(1.1*side)+1, 下一行行顶-1, 图高)]。
            // 起点不能高于 0.4*side（合成图放大后箭头更大，0.5*side 会切掉箭头上沿），终点不超过下一行行顶。
            let top=self.rows[i].0 as f64;
            let x=(self.x as f64+1.4*side).round() as u32;
            let y=(top+0.4*side).round() as u32;
            let next=self.rows.get(i+1).map_or(i64::MAX,|r|r.0 as i64-1);
            let end=(top+(1.1*side).round()+1.) as i64;let end=end.min(next).min(img.height() as i64);
            (x,y,end)
        };
        let ok=x<img.width() && end>y as i64 && end<=img.height() as i64;
        if debug_enabled(){eprintln!("vision::sequence i={i} window x={x} y={y}..{end} -> {ok}");}
        if !ok{return None}
        let keys=arrows(&crop_imm(img,x,y,img.width()-x,(end-y as i64) as u32).to_image(),screen_h);
        if debug_enabled(){eprintln!("vision::sequence i={i} keys={keys:?}");}
        keys
    }

    // 手动刷新时逐行核对。两帧各定位一次，不让末行的增减或漂移影响已对齐的行。
    pub fn same_row(&self, next: &Self, index: usize) -> bool {
        let tol = (self.side.min(next.side) / 8).max(2);
        if self.x.abs_diff(next.x) > tol || self.side.abs_diff(next.side) > tol {
            return false;
        }
        match (self.rows.get(index), next.rows.get(index)) {
            (Some(a), Some(b)) => a.0.abs_diff(b.0) <= tol,
            // 回退公式没有逐行坐标，只在两次均分布局一致时采信。
            _ => self.rows.is_empty() && next.rows.is_empty() && self.count == next.count
                && index < self.count as usize && self.y.abs_diff(next.y) <= tol
                && self.span.abs_diff(next.span) <= tol,
        }
    }

    // 上一版的整表复核仅留作离线回归对照。
    #[cfg(test)]
    pub fn confirmed_sequence(&self, first:&RgbImage, last:&RgbImage, index:usize, height:i32)->Option<Vec<usize>> {
        let next=Self::find(last)?;
        if self.count!=next.count || index>=self.count as usize { return None; }
        let tol=(self.side/8).max(2) as i64;
        let aligned=if self.rows.is_empty() && next.rows.is_empty(){true}else{
            self.rows.len()==next.rows.len() && self.rows.iter().zip(&next.rows).all(|(a,b)|(a.0 as i64-b.0 as i64).abs()<=tol)
        };
        let seq=self.sequence(first,index,height);
        let again=if aligned{next.sequence(last,index,height)}else{None};
        if debug_enabled(){eprintln!("vision::confirmed index={index} count={}/{} aligned={aligned} first={seq:?} last={again:?}",self.count,next.count);}
        let seq=seq?;
        (aligned && seq.len()>=3 && again.as_ref()==Some(&seq)).then_some(seq)
    }

    // 方案一·复核诊断（C）：判定结果与 confirmed_sequence 完全一致，另返回一行细节文本（缓存帧/实时帧的图标数、行数、行顶、选中行方向序列、对齐情况与未通过的具体原因）。
    #[cfg(test)]
    pub fn confirmed_sequence_detail(&self, first:&RgbImage, last:&RgbImage, index:usize, height:i32) -> (Option<Vec<usize>>, String) {
        let tol=(self.side/8).max(2) as i64;
        let fmt_seq=|s:&Option<Vec<usize>>|s.as_ref().map(|v|format!("Some({v:?})")).unwrap_or_else(||"无".into());
        let head=|l:&List|if l.rows.is_empty(){format!("x={} y={} side={} 旧公式 count={} rows=0",l.x,l.y,l.side,l.count)}else{format!("x={} y={} side={} count={} rows={} tops={:?}",l.x,l.y,l.side,l.count,l.rows.len(),l.rows.iter().map(|r|r.0).collect::<Vec<_>>())};
        let Some(next)=Self::find(last) else{
            return (None,format!("缓存[{}] | 实时[未找到战备列表] | 选中行={index} 容差={tol}px | 未通过：实时帧未找到战备列表",head(self)));
        };
        let cache_seq=self.sequence(first,index,height);
        let (aligned,aligned_note)=if self.rows.is_empty() && next.rows.is_empty(){(true,"两帧均走旧公式".to_string())}else{
            let max_diff=self.rows.iter().zip(&next.rows).map(|(a,b)|(a.0 as i64-b.0 as i64).abs()).max();
            (self.rows.len()==next.rows.len() && max_diff.is_some_and(|d|d<=tol),
             format!("缓存 {} 行 / 实时 {} 行 / 同行行顶最大差 {}",self.rows.len(),next.rows.len(),max_diff.map_or_else(||"无".into(),|d|format!("{d}px"))))
        };
        let live_seq=if aligned{next.sequence(last,index,height)}else{None};
        let (result,reason)=if self.count!=next.count{
            (None,format!("图标数量不一致：缓存 {} 个，实时 {} 个",self.count,next.count))
        }else if index>=self.count as usize{
            (None,format!("选中行号 {index} 超出图标数量 {}",self.count))
        }else if !aligned{
            (None,"行位置未对齐".to_string())
        }else if cache_seq.as_ref().is_none_or(|s|s.len()<3){
            (None,format!("缓存帧选中行方向序列为空或少于 3 键（{}）",fmt_seq(&cache_seq)))
        }else if live_seq.as_ref().is_none_or(|s|s.len()<3){
            (None,format!("实时帧选中行方向序列为空或少于 3 键（{}）",fmt_seq(&live_seq)))
        }else if cache_seq!=live_seq{
            (None,"两帧方向序列不一致".to_string())
        }else{(cache_seq.clone(),"通过".to_string())};
        let verdict=if result.is_some(){"通过"}else{"未通过"};
        let info=format!("缓存[{} 选中行序列={}] | 实时[{} 选中行序列={}] | 选中行={index} 对齐={aligned}（{aligned_note}，容差 {tol}px） | {verdict}：{reason}",head(self),fmt_seq(&cache_seq),head(&next),fmt_seq(&live_seq));
        (result,info)
    }
}


fn flood(p:&mut [u8],w:usize,start:usize,new:u8)->Vec<usize>{
    let old=p[start];let mut pts=vec![start];p[start]=new;let mut head=0;
    while head<pts.len(){let i=pts[head];head+=1;
        for j in [i.wrapping_sub(w),i+w,if i%w!=0{i-1}else{i},if i%w+1<w{i+1}else{i}]{
            if j<p.len() && p[j]==old{p[j]=new;pts.push(j)}
        }
    }pts
}

fn bounds(points: &[usize], w: usize) -> (usize, usize, usize, usize) {
    let (mut x, mut y, mut r, mut b) = (w, usize::MAX, 0, 0);
    for &j in points {
        x = x.min(j % w); r = r.max(j % w);
        y = y.min(j / w); b = b.max(j / w);
    }
    (x, y, r-x, b-y)
}

// 返回顺序按 [下、左、上、右]，与原 PIL 版四侧的白像素计数对应。
pub fn arrows(img:&RgbImage,screen_h:i32)->Option<Vec<usize>>{
    let (w,h)=(img.width() as usize,img.height() as usize);if w<5||h<5{return None}
    let l:Vec<_>=img.pixels().map(|p|{let [r,g,b]=p.0.map(i32::from);(r*299+g*587+b*114+500)/1000}).collect();
    let mut grad=vec![0f32;w*h];let mut peak=0f32;
    for y in 1..h-1{for x in 1..w-1{let i=y*w+x;
        let a=l[i+w+1]-l[i-w-1];let b=l[i-w+1]-l[i+w-1];
        let gx=a+b+2*(l[i+1]-l[i-1]);let gy=a-b+2*(l[i+w]-l[i-w]);
        grad[i]=((gx*gx+gy*gy) as f32).sqrt();peak=peak.max(grad[i]);
    }}if peak==0.{return None}
    let mut p:Vec<_>=grad.into_iter().map(|g|u8::from((g/peak*255.) as u8>40)).collect();
    let area=(screen_h as f64/64.).powi(2);let mut rects=vec![];
    let fits = |a: usize, b: usize| (area*0.5..=area*1.8).contains(&((a*b) as f64))
        && (0.7..=1.3).contains(&(a as f64/b as f64));
    let mut merged = Vec::new();
    for i in 0..p.len(){if p[i]!=1{continue}
        let component=flood(&mut p,w,i,2);if component.len()<10{for j in component{p[j]=0}continue}
        let (x,y,a,b) = bounds(&component,w);
        if fits(a,b) { rects.push((x,y,a,b)); }
        else if (y==1 || y+b==h-2) && b*5 >= h*4 {
            // 背景明暗分界可能把箭头粘到 Sobel 窗口边缘。只复查触边且跨越至少 80% 窗高的异常框。
            merged.push(x..=x+a);
        }
    }
    let contrast = |(x,y,a,b):(usize,usize,usize,usize)| {
        let center = l[(y+b/2)*w+x+a/2];
        let bg = (l[y*w+x]+l[y*w+x+a]+l[(y+b)*w+x]+l[(y+b)*w+x+a])/4;
        (center-bg>35).then_some((bg+center)/2)
    };
    // 仅在可疑区域内按同行箭头的亮度重新找独立亮芯，不根据间距猜方向。
    if rects.len() >= 2 && !merged.is_empty() {
        if let Some(cut) = rects.iter().copied().filter_map(contrast).max() {
            let mut core = vec![0;w*h];
            for cols in merged {
                for y in 1..h-1 {
                    for x in cols.clone() { core[y*w+x] = u8::from(l[y*w+x] > cut); }
                }
            }
            for i in 0..core.len() {
                if core[i]==0 { continue; }
                let points = flood(&mut core,w,i,0);
                if points.len()<10 { continue; }
                let (x,y,a,b) = bounds(&points,w);
                if !fits(a,b) || contrast((x,y,a,b)).is_none() { continue; }
                if rects.iter().all(|&(sx,sy,sw,sh)| (x+a < sx || sx+sw < x)
                    && (y+b/2).abs_diff(sy+sh/2) <= sh/4) {
                    rects.push((x,y,a,b));
                }
            }
        }
    }
    if rects.is_empty(){return None}rects.sort_unstable();
    for &(x,y,a,b) in &rects{let i=(y+b/2)*w+x+a/2;if p[i]==0{flood(&mut p,w,i,2);}}
    rects.into_iter().map(|(x,y,a,b)|{
        if a<5||b<5{return None}let mut counts=[0usize;4];
        for dy in 0..b{for dx in 0..a{if p[(y+dy)*w+x+dx]!=0{
            counts[0]+=usize::from(dy<b/5);counts[1]+=usize::from(dx>=a-a/5);counts[2]+=usize::from(dy>=b-b/5);counts[3]+=usize::from(dx<a/5);
        }else if (a/3..a/3*2).contains(&dx) && (b/3..b/3*2).contains(&dy){return None}}}
        // 1080p 的 16px 箭头，Sobel 双边缘会占满 1/5 分区，误判上下方向。
        // 高反差时用亮芯在四边的覆盖面积复核；低反差保留原版轮廓判定。
        if let Some(cut)=contrast((x,y,a,b)){
            let mut bright=[0usize;4];
            for dy in 0..=b{for dx in 0..=a{if l[(y+dy)*w+x+dx]>cut{
                bright[0]+=usize::from(dy<a.min(b)/4);bright[1]+=usize::from(dx>a-a.min(b)/4);bright[2]+=usize::from(dy>b-a.min(b)/4);bright[3]+=usize::from(dx<a.min(b)/4);
            }}}
            let peak=*bright.iter().max()?;if bright.iter().filter(|&&n|n==peak).count()==1{counts=bright}
        }
        let max=*counts.iter().max()?;if counts.iter().filter(|&&n|n==max).count()!=1{return None}
        counts.iter().position(|&n|n==max)
    }).collect()
}

#[cfg(test)]
pub fn equipment_image(height:i32,offset:usize)->RgbImage {
    let mut img=RgbImage::new(240,210);
    img[(1,2)]=Rgb(HUD_COLORS[1]);
    for (row,colour) in [1,2,4,5].into_iter().enumerate() {
        for y in 0..42 { for x in 0..42 {
            if x<3 || x>=39 || y<3 || y>=39 {img[(8+x,8+48*row as u32+y)]=Rgb(HUD_COLORS[colour]);}
        }}
    }
    let r=height/150;
    for i in 0..4 {
        for y in -r..=r {for x in -r..=r {
            let (u,v)=match (i+offset)%4 {0=>(x,y),1=>(y,-x),2=>(x,-y),_=>(y,x)};
            let on=if v<0 {u.abs()<=r/3} else {u.abs()<=r-v};
            img[((82+i as i32*34+x) as u32,(87+y) as u32)]=Rgb([if on{255}else{0};3]);
        }}
    }
    img
}

#[test]
fn equipment_two_frames_and_directions() {
    for height in [1080i32, 1440, 1600] {
        let first=equipment_image(height,0);
        let list=List::find(&first).unwrap();
        assert_eq!(list.icons(&first).len(),4);
        assert_eq!(list.confirmed_sequence(&first,&first,1,height),Some(vec![0,1,2,3]),"{height}p");
        let changed=equipment_image(height,1);
        assert_eq!(list.sequence(&changed,1,height),Some(vec![1,2,3,0]));
        assert!(list.confirmed_sequence(&first,&changed,1,height).is_none());
        assert!(list.confirmed_sequence(&first,&first,0,height).is_none());
    }
}

#[test]
#[ignore="本地战备截图回放"]
fn replay_equipment(){
    let dir=crate::config::temp_dir();let img=image::open(dir.join("_all_equipment.png")).unwrap().into_rgb8();let height=(img.height() as f64/0.45).round() as i32;
    let start=std::time::Instant::now();let list=List::find(&img).unwrap();let icons=list.icons(&img);println!("icons={} {:?}",icons.len(),start.elapsed());
    for i in 0..icons.len(){let t=std::time::Instant::now();let keys=list.sequence(&img,i,height);println!("{i} {keys:?} {:?}",t.elapsed())}
    for factor in [1440,1600,2160]{
        let scale=|n:u32| (n*factor+540)/1080;
        let resized=image::imageops::resize(&img,scale(img.width()),scale(img.height()),image::imageops::FilterType::Triangle);
        let scaled=List::find(&resized).expect("放大留存截图后仍应找到列表");
        let same=(0..icons.len()).filter(|&i|list.sequence(&img,i,height).is_some_and(|expected|scaled.sequence(&resized,i,factor as i32)==Some(expected))).count();
        println!("scaled {factor}p icons={} matching_sequences={same}",scaled.count);
        assert_eq!(scaled.count,list.count);
        assert_eq!(same,(0..icons.len()).filter(|&i|list.sequence(&img,i,height).is_some()).count());
    }
    let path=std::fs::read_dir(dir).unwrap().flatten().find(|e|e.file_name().to_string_lossy().starts_with("edges1-")).unwrap();
    let row=image::open(path.path()).unwrap().into_rgb8();let t=std::time::Instant::now();let keys=arrows(&row,height);println!("edges1={keys:?} {:?}",t.elapsed());assert!(keys.is_some());
}

#[cfg(test)]
fn dense_equipment_image(rows:usize,pitch:u32,height:i32,offset:usize)->RgbImage {
    // 模拟新版 UI：8 行、行距 46px（旧样本 49px）、金色边框 42px 高，第 1 行含 4 个方向箭头。
    let h=17+pitch*rows as u32+8;
    let mut img=RgbImage::new(268,h);
    img[(1,2)]=Rgb(HUD_COLORS[1]);
    for k in 0..rows as u32 {
        let t=17+pitch*k;
        for y in 0..42u32 {for x in 0..43u32 {
            if x<3 || x>=40 || y<3 || y>=40 {img[(14+x,t+y)]=Rgb(HUD_COLORS[1]);}
        }}
    }
    let r=height/150;let top1=(17+pitch+4) as i32;
    for i in 0..4usize {
        for y in -r..=r {for x in -r..=r {
            let (u,v)=match (i+offset)%4 {0=>(x,y),1=>(y,-x),2=>(x,-y),_=>(y,x)};
            let on=if v<0 {u.abs()<=r/3} else {u.abs()<=r-v};
            img[((84+i as i32*34+x) as u32,(top1+28+y) as u32)]=Rgb([if on{255}else{0};3]);
        }}
    }
    img
}

#[test]
fn equipment_dense_rows_detected() {
    // 新版 UI 行距 46.3px：旧公式按 span/count 均分会把 8 行算成 7 行。这里 8 行必须全部识别，图标不跨行，方向仍一一对应。
    for height in [1080i32, 1440, 1600] {
        let first=dense_equipment_image(8,46,height,0);
        let list=List::find(&first).unwrap();
        assert!(!list.rows.is_empty(),"应走按行检测路径");
        assert_eq!((list.count,list.icons(&first).len()),(8,8),"{height}p 图标数");
        assert_eq!(list.rows.len(),8,"{height}p 行数");
        assert_eq!(list.rows[0].0,20,"{height}p 首行行顶");
        assert!(list.rows.windows(2).all(|w|w[1].0-w[0].0==46),"{height}p 行距");
        let icons=list.icons(&first);
        assert!(icons.iter().all(|i|i.height()==46 && i.width()==46),"{height}p 图标裁剪不跨行");
        assert_eq!(list.confirmed_sequence(&first,&first,1,height),Some(vec![0,1,2,3]),"{height}p");
        let changed=dense_equipment_image(8,46,height,1);
        assert_eq!(list.sequence(&changed,1,height),Some(vec![1,2,3,0]),"{height}p 换位");
        assert!(list.confirmed_sequence(&first,&changed,1,height).is_none(),"{height}p 换位应放弃");
        assert!(list.confirmed_sequence(&first,&first,0,height).is_none(),"{height}p 空行应放弃");
    }
}

#[test]
fn equipment_arrow_crossed_by_background_edge() {
    // 亮芯不变。两帧的背景明暗分界相差 1px，均穿过第 2 个箭头。
    let frame = |offset, edge| {
        let mut img = dense_equipment_image(8, 46, 1080, offset);
        for (x, _, pixel) in img.enumerate_pixels_mut() {
            if x >= 70 {
                let gray = if pixel[0] == 255 { 200 } else if x < edge { 60 } else { 90 };
                *pixel = Rgb([gray; 3]);
            }
        }
        img
    };
    for offset in 0..4 {
        let first = frame(offset, 118);
        let second = frame(offset, 119);
        let list = List::find(&first).unwrap();
        let expected = (0..4).map(|i| (i + offset) % 4).collect();
        assert_eq!(list.confirmed_sequence(&first, &second, 1, 1080), Some(expected));
        assert!(list.confirmed_sequence(&first, &second, 0, 1080).is_none());
        assert!(list.confirmed_sequence(&first, &frame(offset+1, 119), 1, 1080).is_none());
    }
    // 真正的三键行：末端只有明暗分界，不能补出第四键。
    let three = |edge| {
        let mut img = frame(0, edge);
        for (x, _, pixel) in img.enumerate_pixels_mut() {
            if x >= 170 { *pixel = Rgb([if x < edge {60} else {90}; 3]); }
        }
        img
    };
    let first = three(186);
    assert_eq!(List::find(&first).unwrap().confirmed_sequence(&first, &three(187), 1, 1080), Some(vec![0,1,2]));
}

#[test]
#[ignore="本地新 UI 战备截图回放"]
fn replay_equipment_new_ui(){
    // 样本在 %USERPROFILE%\Pictures\hd2_temp_img：_all_equipment_new.png 为用户新 UI 截图按 INI 区域(38,64,268,486)裁剪，
    // _all_equipment_hover.png 为含悬停虚线行与冷却行的列表截图（均为 1080p 截图，屏幕高按 1080 计）。
    let dir=crate::config::temp_dir();
    let cases:[(&str,[Option<Vec<usize>>;8]);2]=[
        ("_all_equipment_new.png",[None,Some(vec![2,0,3,2]),Some(vec![0,0,2,3]),Some(vec![2,1,1,3,0,0]),Some(vec![2,3,3]),Some(vec![0,1,0,2,1]),Some(vec![0,1,3,0,1,3]),Some(vec![0,2,3,2,1,2])]),
        ("_all_equipment_hover.png",[None,Some(vec![2,0,3,2]),Some(vec![0,0,2,3]),Some(vec![2,1,1,3,0,0]),Some(vec![2,3,3]),Some(vec![2,3,1,3]),None,Some(vec![0,1,3,0,0])]),
    ];
    for (name,expected) in cases {
        let img=image::open(dir.join(name)).unwrap().into_rgb8();let height=1080i32;
        let list=List::find(&img).expect("应找到战备列表");let icons=list.icons(&img);
        println!("{name}: x={} y={} side={} rows={} tops={:?} legacy={}",list.x,list.y,list.side,list.rows.len(),list.rows.iter().map(|r|r.0).collect::<Vec<_>>(),list.rows.is_empty());
        assert_eq!(icons.len(),8,"{name} 应显示 8 个图标");
        assert_eq!(list.rows.len(),8,"{name} 应分出 8 行");
        assert_eq!(list.count,8,"{name} count");
        for i in 0..icons.len(){
            let keys=list.sequence(&img,i,height);println!("  {i} {keys:?}");
            assert_eq!(keys,expected[i],"{name} 第 {i} 行");
        }
        for factor in [1440,1600,2160] {
            let scale=|n:u32| (n*factor+540)/1080;
            let resized=image::imageops::resize(&img,scale(img.width()),scale(img.height()),image::imageops::FilterType::Triangle);
            let scaled=List::find(&resized).expect("放大后仍应找到列表");
            let same=(0..icons.len()).filter(|&i|scaled.sequence(&resized,i,factor as i32)==expected[i]).count();
            println!("  scaled {factor}p rows={} tops={:?} matching={same}/8",scaled.rows.len(),scaled.rows.iter().map(|r|r.0).collect::<Vec<_>>());
            assert_eq!(scaled.rows.len(),8,"{name} {factor}p 行数");
            assert_eq!(same,8,"{name} {factor}p 序列应与 1080p 一致");
        }
    }
}

// ===== 方案一·CD 缓存修复（A+C）新增测试 =====

#[test]
fn chain_bands_skips_icon_inner_line(){
    // 用户 CD 场景截图（2026-12-30，1920×1080 屏幕左上部分）按 INI 区域裁出的 288×486 区域内，边缘分 ≥0.85 的合并横带（区域纵坐标，含起止）：
    // 前 7 带是行 1..7 的边框带；(321,325) 是第 7 行“新星”图标里的步枪横线（假带）；(334,346) 是行 7 底边+行 8 顶边；(383,386) 是行 8 底边。
    let bands=[(5,8),(48,56),(94,112),(142,145),(193,201),(236,249),(284,298),(321,325),(334,346),(383,386)];
    let side=41u32;let lo=((side as f64)*0.8) as i64 as f64;let hi=((side as f64)*1.5) as i64 as f64;
    let old=chain_bands_greedy(&bands,lo,hi);
    let new=chain_bands(&bands,lo,hi);
    // 旧贪心：收下假带 (321,325)（与上一带 (284,298) 中心距 32 = lo_gap，不小于 lo_gap 故被收下）→ 真边界带 (334,346) 距假带仅 17 被跳过
    // → 末行底边带 (383,386) 距假带 61.5 > hi_gap(61) 提前结束 → 8 带 → count=7，末行整行丢失。
    assert_eq!(old.len(),8,"旧贪心在用户 CD 场景上得到 8 带（7 行），复现问题");
    assert!(old.contains(&(321,325)) && !old.contains(&(334,346)));
    // 新链：排除假带、收下真边界带 (334,346) 并把末行底边带 (383,386) 接在链尾 → 9 带 → count=8，8 行齐全。
    assert_eq!(new,vec![(5,8),(48,56),(94,112),(142,145),(193,201),(236,249),(284,298),(334,346),(383,386)]);
}

#[cfg(test)]
fn dense_equipment_rows(rows:usize,pitch:u32,height:i32)->RgbImage{
    // 模拟 1080p 实测版式：图标框 43×42、行距 pitch、左侧金色角点 (1,2)；第 1 行（行顶 17+pitch）画 4 个方向箭头。
    let h=17+pitch*rows as u32+8;
    let mut img=RgbImage::new(268,h);img[(1,2)]=Rgb(HUD_COLORS[1]);
    for k in 0..rows as u32{
        let t=17+pitch*k;
        for y in 0..42u32{for x in 0..43u32{
            if x<3 || x>=40 || y<3 || y>=40{img[(14+x,t+y)]=Rgb(HUD_COLORS[1]);}
        }}
    }
    let r=height/150;let top1=(17+pitch+4) as i32;
    for i in 0..4usize{
        for y in -r..=r{for x in -r..=r{
            let (u,v)=match i{0=>(x,y),1=>(y,-x),2=>(x,-y),_=>(y,x)};
            let on=if v<0{u.abs()<=r/3}else{u.abs()<=r-v};
            img[((84+i as i32*34+x) as u32,(top1+28+y) as u32)]=Rgb([if on{255}else{0};3]);
        }}
    }
    img
}

#[test]
fn equipment_inner_bright_line_keeps_row_count(){
    // 合成回归：8 行、行距 48、side=41，与用户 1080p 截图同一版式；在第 7 行图标内部（行顶+24..+29）画一条横贯整列的亮线模拟“新星步枪横线”。
    // 该亮线与行 7 顶边带中心距 32（= lo_gap）、与行 7 底边带中心距 40（≤ hi_gap），旧贪心会收下它并挤掉后续真边界带；新链必须仍得 8 行。
    let pitch=48u32;let height=1080i32;
    for width in [1usize,2,3,5]{
        let mut img=dense_equipment_rows(8,pitch,height);
        let t6=17+pitch*6; // 第 7 行行顶
        for y in (t6+24)..(t6+24+width as u32){for x in 15..=56u32{img[(x,y)]=Rgb(HUD_COLORS[1]);}}
        let list=List::find(&img).expect("应找到战备列表");
        assert!(!list.rows.is_empty(),"亮线宽 {width}px：应走按行检测路径");
        assert_eq!((list.count,list.rows.len(),list.icons(&img).len()),(8,8,8),"亮线宽 {width}px：应分出 8 行");
        let tops:Vec<u32>=list.rows.iter().map(|r|r.0).collect();
        assert!(tops.windows(2).all(|w|w[1]-w[0]==pitch),"亮线宽 {width}px：行距应恒为 48，tops={tops:?}");
        assert_eq!(tops[7],20+pitch*7,"亮线宽 {width}px：第 8 行行顶");
        assert_eq!(list.sequence(&img,1,height),Some(vec![0,1,2,3]),"亮线宽 {width}px：第 2 行箭头");
        assert_eq!(list.confirmed_sequence(&img,&img,1,height),Some(vec![0,1,2,3]),"亮线宽 {width}px：同一帧两帧复核通过");
        for i in [0usize,6,7]{assert_eq!(list.sequence(&img,i,height),None,"亮线宽 {width}px：第 {} 行无箭头",i+1);}
    }
}

#[test]
fn equipment_cd_scene_keeps_last_row(){
    // 真实样本回归（A）：用户 CD 失败场景截图按 INI 区域 (2%,7%,15%,45%) 裁出的 288×486 区域（PNG 存于 tests/data，源自 webp 有损截图）。
    // 截图时 8 行全部显示；修复前 detect_rows 把第 7 行新星图标内的步枪横线当横带 → 只分 7 行、丢末行自动哨戒炮；
    // 修复后应分 8 行，且 8 行箭头与画面一一对应，同一帧两帧复核对每个有箭头/有方向的行都能通过。
    let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("data").join("cd_region_288x486.png");
    let img=image::open(path).expect("tests/data/cd_region_288x486.png 应存在").into_rgb8();
    let height=1080i32;
    let list=List::find(&img).expect("应找到战备列表");
    assert_eq!((list.x,list.y,list.side),(15,7,41));
    assert_eq!((list.count,list.rows.len(),list.icons(&img).len()),(8,8,8),"应分出 8 行（修复前为 7 行，丢末行）");
    let tops:Vec<u32>=list.rows.iter().map(|r|r.0).collect();
    assert_eq!(tops,[8,57,105,153,201,249,297,345],"8 行行顶");
    // 方向序列（下=0 左=1 上=2 右=3）：增援(就位)=无、SOS=↑↓→↑、重新补给=↓↓↑→、秃鹫=↑←↓↓↑↑、轨道120=→→↓←→↓、轨道380=→↓↑↑←↓↓、新星=↓←→↓↓、自动哨戒炮=↓↑→↑←↑。
    let expected:[Option<Vec<usize>>;8]=[None,Some(vec![2,0,3,2]),Some(vec![0,0,2,3]),Some(vec![2,1,0,0,2,2]),Some(vec![3,3,0,1,3,0]),Some(vec![3,0,2,2,1,0,0]),Some(vec![0,1,3,0,0]),Some(vec![0,2,3,2,1,2])];
    for i in 0..8{
        assert_eq!(list.sequence(&img,i,height),expected[i],"第 {} 行箭头序列",i+1);
        assert_eq!(list.confirmed_sequence(&img,&img,i,height),expected[i],"第 {} 行同帧两帧复核",i+1);
    }
}

#[test]
fn confirm_detail_matches_confirmed_sequence_and_explains_cd_scene(){
    // 复核诊断（C）：confirmed_sequence_detail 的判定必须与 confirmed_sequence 完全一致，并在未通过时写明原因。
    let first=dense_equipment_image(8,46,1080,0);
    let list=List::find(&first).unwrap();
    let changed=dense_equipment_image(8,46,1080,1);
    let check=|a:&RgbImage,b:&RgbImage,index:usize|{
        let (r,info)=list.confirmed_sequence_detail(a,b,index,1080);
        assert_eq!(r,list.confirmed_sequence(a,b,index,1080),"诊断判定必须与 confirmed_sequence 一致");
        (r,info)
    };
    let (r,info)=check(&first,&first,1);assert!(r.is_some() && info.contains("通过"));
    let (r,info)=check(&first,&changed,1);assert!(r.is_none() && info.contains("两帧方向序列不一致"),"{info}");
    let (r,info)=check(&first,&first,0);assert!(r.is_none() && info.contains("少于 3 键"),"{info}");
    let (r,info)=check(&first,&first,99);assert!(r.is_none() && info.contains("超出"),"{info}");
    let (r,info)=check(&first,&RgbImage::new(240,210),1);assert!(r.is_none() && info.contains("实时帧未找到战备列表"),"{info}");
    // CD 场景：缓存帧是 8 行（修复后同一画面不再翻成 7 行），实时帧若是另一种 7 行画面（同一截图底部裁掉末行后用黑色补齐到同尺寸，模拟“尺寸相同但只分出 7 行”），
    // 诊断应明确指出“图标数量不一致：缓存 8 个，实时 7 个”，并列出两帧行数、行顶与选中行方向序列。
    let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("data").join("cd_region_288x486.png");
    let full=image::open(&path).unwrap().into_rgb8();
    let seven=RgbImage::from_fn(full.width(),full.height(),|x,y|if y<348{*full.get_pixel(x,y)}else{Rgb([0;3])});
    let cache=List::find(&full).unwrap();assert_eq!(cache.count,8);
    let live=List::find(&seven).unwrap();assert_eq!(live.count,7);
    let (r,info)=cache.confirmed_sequence_detail(&full,&seven,4,1080);
    assert_eq!(r,cache.confirmed_sequence(&full,&seven,4,1080));assert!(r.is_none());
    println!("CD 诊断示例：{info}");
    assert!(info.contains("图标数量不一致：缓存 8 个，实时 7 个"),"{info}");
    assert!(info.contains("缓存[x=15 y=7 side=41 count=8 rows=8 tops=[8, 57, 105, 153, 201, 249, 297, 345] 选中行序列=Some([3, 3, 0, 1, 3, 0])"),"{info}");
    assert!(info.contains("实时[x=15 y=7 side=41 count=7 rows=7 tops=[9, 57, 105, 153, 201, 249, 297] 选中行序列=无]"),"对齐失败时实时序列不读取，应显示“无”：{info}");
    assert!(info.contains("对齐=false"),"{info}");
    // 同一 8 行场景的另一帧（裁剪区域高度不变、内容相同的再编码副本）应通过，并给出“通过”。
    let copy=image::load_from_memory(&std::fs::read(path).unwrap()).unwrap().into_rgb8();
    let (r,info)=cache.confirmed_sequence_detail(&full,&copy,4,1080);
    assert!(r.is_some() && info.contains("通过") && !info.contains("未通过"),"{info}");
}

