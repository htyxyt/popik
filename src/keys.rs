use serde::{Deserialize, Serialize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
pub const WAKE: usize = 0;
pub const LOCATE: usize = 1;
pub const STAR: usize = 2;
pub const RENAME: usize = 3;
pub const COPY_PATH: usize = 4;
pub const LABELS: [crate::i18n::Msg; 5] = [
    crate::i18n::Msg::ToggleSearch,
    crate::i18n::Msg::Locate,
    crate::i18n::Msg::ToggleStar,
    crate::i18n::Msg::Rename,
    crate::i18n::Msg::CopyPath,
];
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Chord(pub u32, pub u16);
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "SavedKeys")]
pub struct Keys {
    pub bindings: [Chord; LABELS.len()],
}

// A bare five-element list already meant "four actions + rebuild".
// Wrap the new five actions to distinguish saved preferences unambiguously.
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedKeys {
    Current { bindings: [Chord; LABELS.len()] },
    Legacy(Vec<Chord>),
}
impl TryFrom<SavedKeys> for Keys {
    type Error = &'static str;
    fn try_from(saved: SavedKeys) -> Result<Self, Self::Error> {
        let old = match saved {
            SavedKeys::Current { bindings } => return Ok(Self { bindings }),
            SavedKeys::Legacy(old) => old,
        };
        let mut keys = Self::default();
        match old.as_slice() {
            [wake, locate, star, _, rename, copy] => {
                keys.bindings = [*wake, *locate, *star, *rename, *copy];
            }
            [wake, locate, star, _] | [wake, locate, star, _, _] => {
                keys.bindings[..RENAME].copy_from_slice(&[*wake, *locate, *star]);
                for i in RENAME..LABELS.len() {
                    if keys.bindings[..RENAME].contains(&keys.bindings[i]) {
                        keys.bindings[i] = Chord(0, 0);
                    }
                }
            }
            _ => return Err("Invalid shortcut list"),
        }
        Ok(keys)
    }
}
#[test]
fn old_shortcuts_drop_only_retired_actions() {
    let keys: Keys = serde_json::from_str("[[1,32],[2,13],[2,68],[2,188],[0,116]]").unwrap();
    assert_eq!(keys.bindings[WAKE], Chord(MOD_ALT, VK_SPACE));
    assert!(!keys.bindings.contains(&Chord(0, VK_F5)));
    assert!(!keys.bindings.contains(&Chord(MOD_CONTROL, VK_OEM_COMMA)));
    let custom: Keys =
        serde_json::from_str("[[1,192],[2,13],[2,68],[2,188],[0,117],[6,80]]").unwrap();
    assert_eq!(custom.bindings[WAKE], Chord(MOD_ALT, VK_OEM_3));
    assert_eq!(custom.bindings[RENAME], Chord(0, VK_F6));
    assert_eq!(
        custom.bindings[COPY_PATH],
        Chord(MOD_CONTROL | MOD_SHIFT, VK_P)
    );
    for k in [keys, custom, Keys::default()] {
        assert!(k.valid());
        assert_eq!(
            serde_json::from_str::<Keys>(&serde_json::to_string(&k).unwrap()).unwrap(),
            k
        );
    }
}
impl Default for Keys {
    fn default() -> Self {
        Self {
            bindings: [
                Chord(MOD_ALT, VK_F),
                Chord(MOD_CONTROL, VK_RETURN),
                Chord(MOD_CONTROL, VK_D),
                Chord(0, VK_F2),
                Chord(MOD_CONTROL | MOD_SHIFT, VK_C),
            ],
        }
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
        if self
            .bindings
            .iter()
            .enumerate()
            .any(|(j, k)| i != j && *k == c)
        {
            return Err(crate::i18n::Msg::KeyUsed.text());
        }
        self.bindings[i] = c;
        Ok(())
    }
    pub fn valid(mut self) -> bool {
        self.bindings
            .into_iter()
            .enumerate()
            .all(|(i, c)| (i >= RENAME && c == Chord(0, 0)) || self.assign(i, c).is_ok())
    }
}
#[test]
fn single_press_keys_and_legacy_conflicts() {
    let mut keys = Keys::default();
    assert_eq!(keys.bindings[WAKE].label(), "Alt + F");
    keys.assign(WAKE, Chord(MOD_CONTROL, VK_OEM_3)).unwrap();
    assert_eq!(keys.bindings[WAKE].label(), "Ctrl + `");
    for k in [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN] {
        assert!(keys.assign(WAKE, Chord(MOD_CONTROL, k)).is_err());
    }
    let old: Keys = serde_json::from_str("[[3,32],[0,113],[6,67],[2,188]]").unwrap();
    assert!(old.valid());
    assert_eq!(old.bindings[WAKE], Chord(MOD_CONTROL | MOD_ALT, VK_SPACE));
    assert_eq!(&old.bindings[RENAME..], &[Chord(0, 0); 2]);
}

#[test]
fn shortcut_validation() {
    let mut keys = Keys::default();
    assert!(keys.valid());
    assert!(keys.assign(WAKE, Chord(0, VK_D)).is_err());
    assert!(keys.assign(WAKE, keys.bindings[STAR]).is_err());
    keys.assign(WAKE, Chord(MOD_ALT, VK_SPACE)).unwrap();
    assert_eq!(keys.bindings[WAKE].label(), "Alt + Space");
}
