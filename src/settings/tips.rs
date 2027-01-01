use super::*;
use windows_sys::Win32::UI::Controls::*;

#[derive(Default)]
pub(super) struct Tips {
    // 工具提示窗口由设置窗口拥有；控件使用的 UTF-16 缓冲区保留到窗口销毁。
    text: Vec<Vec<u16>>,
    #[cfg(test)]
    pub hwnd: HWND,
}

impl Tips {
    pub fn install(root: HWND, panel: HWND, fields: &HashMap<String, HWND>) -> Self {
        unsafe {
            InitCommonControls();
            let hwnd = make(root, "tooltips_class32", "", WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                            WS_EX_TOPMOST | WS_EX_NOACTIVATE, (0,0,0,0), 0);
            let mut tips = Self::default();
            if hwnd.is_null() { return tips; }
            #[cfg(test)]
            { tips.hwnd = hwnd; }
            SendMessageW(hwnd, TTM_SETMAXTIPWIDTH, 0, px(340) as _);
            for (name, &field) in fields {
                let Some(help) = message(name) else { continue };
                let mut text = wide(help);
                let mut tool: TTTOOLINFOW = std::mem::zeroed();
                // 无 v6 清单的程序默认使用 ComCtl32 v5，需传 TTTOOLINFO_V2_SIZE。
                tool.cbSize = std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32;
                tool.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
                tool.hwnd = panel;
                tool.uId = field as usize;
                tool.lpszText = text.as_mut_ptr();
                SendMessageW(hwnd, TTM_ADDTOOLW, 0, &tool as *const _ as _);
                tips.text.push(text);
            }
            tips
        }
    }
}

fn message(name: &str) -> Option<&'static str> {
    Some(match name {
        "secret_id" => "只支持 https://api.deepseek.com 或其 /v1 路径。留空使用默认地址。",
        "secret_key" => "请在 Windows 用户环境变量中设置 DEEPSEEK_API_KEY，设置后点击保存。此处只显示状态。",
        "input_hotkey" => "单击后按组合键，全部松开结束录制。若包含 Enter，请取消“输入前回车”。",
        "dialogue_translate_hotkey" => "单击录制。游戏内按一次识别并翻译，再按一次取消或关闭。输入框内的单个字符键用于打字。",
        "input_interval_time" => "相邻字符间隔 0～100 毫秒。长句漏字时可增加间隔。",
        "wait_time_before_input" => "切回目标窗口后等待 0～1000 毫秒再输入。游戏来不及响应时可增加等待。",
        "steam_game_id" => "绝地潜兵 2 的 Steam ID 是 553850。负数关闭联动，正数在下次启动时生效。",
        "crosshair_size" => "准星大小 5～100。松开右键后保留 10 秒，再次按下可继续显示。",
        "equipment_window_size" => "战备圆环直径 300～1000。拖出内圈选取，移回中心取消。",
        "dialogue_lift_height" => "相对于输入框向上移动的距离，负数向下。编辑时预览位置。",
        "input_width" => "输入框宽度 20～1000。",
        "input_height" => "输入框高度 20～1000。",
        "input_right_margin" => "输入框到主屏右侧的距离。按住鼠标中键可临时拖动输入框。",
        "input_bottom_margin" => "输入框到主屏底部的距离。",
        "screenshot_left" | "equipment_left" => "截图左边距占主屏宽度的百分比，与宽度之和不可超过 100%。",
        "screenshot_top" | "equipment_top" => "截图上边距占主屏高度的百分比，与高度之和不可超过 100%。",
        "screenshot_width" | "equipment_width" => "截图宽度占主屏宽度的百分比。请只框选需要识别的区域。",
        "screenshot_height" | "equipment_height" => "截图高度占主屏高度的百分比。请只框选需要识别的区域。",
        "shooting_bottom_wait_time" => "射击选择条下端的延迟参数（毫秒）。",
        "shooting_wait_time" => "射击选择条居中时的等待时间（毫秒）。",
        "shooting_top_wait_time" => "射击选择条顶端的等待时间（毫秒）。",
        "shooting_mouse_move_distance" => "射击前鼠标向左移动的距离，负数向右。",
        "pounce_hotkey" => "单击录制飞扑键，默认 Alt。",
        "melee_attack_hotkey" => "单击录制近战键，默认 F。",
        "equipment_hotkey" => "单击录制战备列表键，默认 Ctrl。",
        "input_before_enter" => "输入前模拟回车打开游戏聊天框。",
        "input_after_enter" => "输入后模拟回车发送。关闭时保留文字供确认。",
        "admin_start" => "下次启动时请求管理员权限。请尽量与游戏保持相同权限。",
        "show_crosshair" => "游戏内按右键显示准星，切换窗口时隐藏。",
        "summon_hotkey" => "单击录制战备圆环快捷键，默认 \\（反斜杠）。可录单键或组合键，仅游戏在前台时生效；不能与输入框、对话翻译、手动截图快捷键相同。",
        "summon_capture_hotkey" => "方案 A：按住圆环键时按一次此键（默认 _，即 Shift + -），连拍两帧并逐行缓存图标和方向。等圆环显示后再松开。灰色斜线图标不可用，换装备或方向变化时请重新截图。",
        "summon_identify_state" => "仅在游戏前台生效。首次按住圆环键时需手动截图。之后按住即显示缓存，拖出内圈选中并松开发送，回到中心取消。按下和松开都不会自动截图，退出程序后缓存清空。",
        "nuclear_bomb_shooting_state" => "按住上方侧键，上下调节延迟，右键切换模式，横向移出取消。",
        "text_recognize_module" => "两种 OCR 均在本机运行。引擎出错时自动切换，未识别到文字时停止。只向 DeepSeek 提交正文。",
        "window_type_limit" => "无限制仅适用于输入框。对话截图默认限游戏，自定义标题模式仅允许匹配的窗口。",
        "customize_program_title" => "填入窗口标题关键词。抓取后可手动缩短，建议使用能唯一识别目标的关键词。",
        "input_method" => "两种方式均逐字输入。兼容模式从英文字母切换到其他字符时补按 Shift。",
        "equipment_key_type" => "与游戏的战备列表操作方式保持一致：按住或按下切换。",
        "summon_equipment_key_type" => "与游戏内的战备方向按键保持一致。选方向键时需在游戏内改键。",
        "border_color" => "截图框和选择指示线颜色。取消选色恢复橙色。",
        "text_color" => "聊天文字默认颜色。取消选色清除颜色。输入框内右键可临时改变。",
        key if key.starts_with("color-") => "单击选色，取消则使用默认文字颜色。",
        key if key.starts_with("text-") => "在输入框中按 Ctrl + 对应数字调用。留空可只切换颜色，Ctrl + 0 清空文字和颜色。",
        _ => return None,
    })
}
