//! FishBone's palette, ported from the Electron client's `styles.css` tokens.
//!
//! We keep the same semantic token names (ink / rail / fill / type-*) so the
//! two UIs stay easy to compare side by side.

use gpui_kit::{Hsla, rgb};

fn hex(value: u32) -> Hsla {
    Hsla::from(rgb(value))
}

fn tint(value: u32, alpha: f32) -> Hsla {
    let mut color = Hsla::from(rgb(value));
    color.a = alpha;
    color
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct Palette {
    pub is_dark: bool,
    pub app_bg: Hsla,
    pub rail: Hsla,
    pub rail_hover: Hsla,
    pub rail_active: Hsla,
    pub panel: Hsla,
    pub surface: Hsla,
    /// 右侧内容区底色（dark #181818 / light #ffffff）
    pub content_bg: Hsla,
    /// 二级栏底色（dark #1d1d1d / light #fdfdfd，用户色卡）
    pub secondary_bg: Hsla,
    /// 外壳回退底色（玻璃未激活时 topbar/一级功能栏用）
    pub shell_bg: Hsla,
    /// 玻璃外壳叠加色：light 为白色半透明提亮（让 Sidebar 玻璃更浅），dark 透明
    pub glass_shell_tint: Hsla,
    /// 一级功能栏 idle 图标（旧端固定 #808080）
    pub rail_idle_icon: Hsla,
    /// 筛选按钮 hover / 展开选中态共用的底色（浅色取实测 hover #f5f5f5）
    pub control_hover_bg: Hsla,
    /// 控制舱（首页）语义色与卡片表头：对齐旧端 --cockpit-*
    pub cockpit_blue: Hsla,
    pub cockpit_amber: Hsla,
    pub cockpit_green: Hsla,
    pub cockpit_red: Hsla,
    pub cockpit_header: Hsla,
    pub fill: Hsla,
    pub fill_hover: Hsla,
    pub card: Hsla,
    pub ink: Hsla,
    pub ink2: Hsla,
    pub muted: Hsla,
    pub line: Hsla,
    pub divider: Hsla,
    /// Table header surface. Light uses the old cockpit header color (#f7f7f7).
    pub table_head: Hsla,
    pub rail_icon: Hsla,
    pub rail_icon_active: Hsla,
    pub danger: Hsla,
    pub type_req: Hsla,
    pub type_bug: Hsla,
    pub type_ins: Hsla,
    pub type_ver: Hsla,
    pub switch_on: Hsla,
    pub code_add: Hsla,
    pub code_del: Hsla,
    pub high_fg: Hsla,
    pub high_bg: Hsla,
    pub mid_fg: Hsla,
    pub mid_bg: Hsla,
    pub verify_fg: Hsla,
    pub verify_bg: Hsla,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            is_dark: false,
            app_bg: hex(0xf2f0ec),
            rail: hex(0xfafafa),
            rail_hover: hex(0xededed),
            rail_active: hex(0xe5e5e5),
            panel: hex(0xfcfcfc),
            surface: hex(0xffffff),
            content_bg: hex(0xffffff),
            secondary_bg: hex(0xfdfdfd),
            shell_bg: hex(0xfafafa),
            glass_shell_tint: tint(0xffffff, 0.55),
            rail_idle_icon: hex(0x808080),
            control_hover_bg: hex(0xf5f5f5),
            cockpit_blue: hex(0x2759ad),
            cockpit_amber: hex(0x88580e),
            cockpit_green: hex(0x217551),
            cockpit_red: hex(0xc93a3a),
            cockpit_header: hex(0xf7f7f7),
            fill: hex(0xefefef),
            fill_hover: hex(0xe7e7e7),
            card: hex(0xf7f7f7),
            ink: hex(0x1a1c1f),
            ink2: hex(0x454545),
            muted: hex(0x8c8c8c),
            line: hex(0xebebeb),
            divider: tint(0x000000, 0.14),
            table_head: hex(0xf7f7f7),
            rail_icon: hex(0x5f5f63),
            rail_icon_active: hex(0x1a1c1f),
            danger: hex(0xc93a3a),
            type_req: hex(0x3b9cec),
            type_bug: hex(0xe57373),
            type_ins: hex(0x57c7d4),
            type_ver: hex(0xf97316),
            switch_on: hex(0x34c759),
            code_add: hex(0x279a63),
            code_del: hex(0xd05757),
            high_fg: hex(0xc8402f),
            high_bg: tint(0xd9463b, 0.10),
            mid_fg: hex(0xa1712a),
            mid_bg: tint(0xd69e2e, 0.14),
            verify_fg: hex(0x2f7fc1),
            verify_bg: tint(0x3b9cec, 0.12),
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            app_bg: hex(0x171719),
            rail: hex(0x1c1c1e),
            rail_hover: hex(0x2c2c2f),
            rail_active: hex(0x343437),
            panel: hex(0x1c1c1e),
            surface: hex(0x232325),
            content_bg: hex(0x181818),
            secondary_bg: hex(0x1d1d1d),
            shell_bg: hex(0x202022),
            glass_shell_tint: tint(0xffffff, 0.0),
            rail_idle_icon: hex(0x808080),
            control_hover_bg: hex(0x343437),
            cockpit_blue: hex(0x91b7ff),
            cockpit_amber: hex(0xf0c479),
            cockpit_green: hex(0x81cfaa),
            cockpit_red: hex(0xff6b6b),
            cockpit_header: hex(0x28282a),
            fill: hex(0x2c2c2f),
            fill_hover: hex(0x343437),
            card: hex(0x303033),
            ink: hex(0xf2f2f2),
            ink2: hex(0xc8c8ca),
            muted: hex(0x8a8a8d),
            line: hex(0x333336),
            divider: tint(0xffffff, 0.16),
            table_head: hex(0x28282a),
            rail_icon: hex(0xb0b0b4),
            rail_icon_active: hex(0xf2f2f2),
            danger: hex(0xff6b6b),
            type_req: hex(0x3b9cec),
            type_bug: hex(0xe57373),
            type_ins: hex(0x57c7d4),
            type_ver: hex(0xf97316),
            switch_on: hex(0x30d158),
            code_add: hex(0x4ed18b),
            code_del: hex(0xff8585),
            high_fg: hex(0xe8837a),
            high_bg: tint(0xd9463b, 0.18),
            mid_fg: hex(0xd9b678),
            mid_bg: tint(0xd69e2e, 0.18),
            verify_fg: hex(0x6fb3f5),
            verify_bg: tint(0x3b9cec, 0.16),
        }
    }
}
