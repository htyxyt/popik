use serde::{Deserialize, Serialize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
pub const WAKE: usize = 0;
pub const LOCATE: usize = 1;
pub const STAR: usize = 2;
pub const OPTIONS: usize = 3;
pub const RENAME: usize = 4;
pub const COPY_PATH: usize = 5;
pub const LABELS: [crate::i18n::Msg; 6] = [
    crate::i18n::Msg::ToggleSearch,
    crate::i18n::Msg::Locate,
    crate::i18n::Msg::ToggleStar,
    crate::i18n::Msg::ShowSettings,
    crate::i18n::Msg::Rename,
    crate::i18n::Msg::CopyPath,
];
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Chord(pub u32, pub u16);
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Chord>")]
pub struct Keys(pub [Chord; LABELS.len()]);
impl TryFrom<Vec<Chord>> for Keys {
    type Error = &'static str;
    fn try_from(mut keys: Vec<Chord>) -> Result<Self, Self::Error> {
        if keys.len() == 5 {
            keys.pop();
        }
        // Legacy lists had four bindings and optionally a rebuild shortcut.
        // Preserve any user binding that already uses a new action's default.
        if keys.len() == RENAME {
            for &key in &Self::default().0[RENAME..] {
                keys.push(if keys.contains(&key) {
                    Chord(0, 0)
                } else {
                    key
                });
            }
        }
        keys.try_into()
            .map(Self)
            .map_err(|_| "Invalid shortcut list")
    }
}
#[test]
fn old_shortcuts_keep_four_custom_keys() {
    let keys: Keys = serde_json::from_str("[[1,32],[2,13],[2,68],[2,188],[0,116]]").unwrap();
    assert_eq!(keys.0[WAKE], Chord(MOD_ALT, VK_SPACE));
    assert!(!keys.0.contains(&Chord(0, VK_F5)));
    assert_eq!(
        serde_json::from_str::<Keys>(&serde_json::to_string(&keys).unwrap()).unwrap(),
        keys
    );
}
impl Default for Keys {
    fn default() -> Self {
        Self([
            Chord(MOD_ALT, VK_OEM_3),
            Chord(MOD_CONTROL, VK_RETURN),
            Chord(MOD_CONTROL, VK_D),
            Chord(MOD_CONTROL, VK_OEM_COMMA),
            Chord(0, VK_F2),
            Chord(MOD_CONTROL | MOD_SHIFT, VK_C),
        ])
    }
}
impl Chord {
    pub fn label(self) -> String {
        let mut parts = Vec::new();
        for (flag, s) in [
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
        ] {
            if self.0 & flag != 0 {
                parts.push(s.to_owned());
            }
        }
        parts.push(match self.1 {
            0 => "—".into(),
            VK_OEM_3 => "`".into(),
            VK_SPACE => "Space".into(),
            VK_RETURN => "Enter".into(),
            VK_OEM_COMMA => ",".into(),
            VK_OEM_PERIOD => ".".into(),
            VK_F1..=VK_F11 => format!("F{}", self.1 - VK_F1 + 1),
            VK_A..=VK_Z | VK_0..=VK_9 => (self.1 as u8 as char).to_string(),
            _ => "?".into(),
        });
        parts.join(" + ")
    }
}
impl Keys {
    pub fn assign(&mut self, i: usize, c: Chord) -> Result<(), &'static str> {
        if c.1 == 0
            || c.0 & !(MOD_CONTROL | MOD_ALT | MOD_SHIFT) != 0
            || c.label().contains('?')
            || c.0 & (MOD_CONTROL | MOD_ALT) == 0 && !(VK_F1..=VK_F11).contains(&c.1)
        {
            return Err(crate::i18n::Msg::KeyRule.text());
        }
        if c == Chord(MOD_ALT, VK_F4)
            || c == Chord(MOD_SHIFT, VK_F10)
            || c.0 == MOD_CONTROL && matches!(c.1, VK_C | VK_V | VK_X | VK_A | VK_Z | VK_G)
        {
            return Err(crate::i18n::Msg::Reserved.text());
        }
        if self.0.iter().enumerate().any(|(j, k)| i != j && *k == c) {
            return Err(crate::i18n::Msg::KeyUsed.text());
        }
        self.0[i] = c;
        Ok(())
    }
    pub fn valid(mut self) -> bool {
        self.0
            .into_iter()
            .enumerate()
            .all(|(i, c)| (i >= RENAME && c == Chord(0, 0)) || self.assign(i, c).is_ok())
    }
}
#[test]
fn single_press_keys_and_legacy_conflicts() {
    let mut keys = Keys::default();
    assert_eq!(keys.0[WAKE].label(), "Alt + `");
    keys.assign(WAKE, Chord(MOD_CONTROL, VK_OEM_3)).unwrap();
    assert_eq!(keys.0[WAKE].label(), "Ctrl + `");
    for k in [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN] {
        assert!(keys.assign(WAKE, Chord(MOD_CONTROL, k)).is_err());
    }
    let old: Keys = serde_json::from_str("[[3,32],[2,13],[6,67],[0,113]]").unwrap();
    assert!(old.valid());
    assert_eq!(old.0[WAKE], Chord(MOD_CONTROL | MOD_ALT, VK_SPACE));
    assert_eq!(&old.0[RENAME..], &[Chord(0, 0); 2]);
}

#[test]
fn shortcut_validation() {
    let mut keys = Keys::default();
    assert!(keys.valid());
    assert!(keys.assign(WAKE, Chord(0, VK_D)).is_err());
    assert!(keys.assign(WAKE, keys.0[STAR]).is_err());
    keys.assign(WAKE, Chord(MOD_ALT, VK_SPACE)).unwrap();
    assert_eq!(keys.0[WAKE].label(), "Alt + Space");
}
