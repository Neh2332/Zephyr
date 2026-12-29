use super::Key;

pub const SHIFT: u64 = 0x2_0000;
pub const CONTROL: u64 = 0x4_0000;
pub const OPTION: u64 = 0x8_0000;
pub const COMMAND: u64 = 0x10_0000;

#[derive(Default)]
pub struct Chords {
    held: Vec<u16>,
    alone: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stroke {
    Press { code: u16, down: bool, flags: u64 },
    Write(char),
}

pub fn code_of(key: u16) -> Option<u16> {
    const LETTERS: [u16; 26] = [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
    const DIGITS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    const EFFS: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    Some(match key {
        8 => 51,
        9 => 48,
        13 => 36,
        27 => 53,
        32 => 49,
        33 => 116,
        34 => 121,
        35 => 119,
        36 => 115,
        37 => 123,
        38 => 126,
        39 => 124,
        40 => 125,
        45 => 114,
        46 => 117,
        48..=57 => DIGITS[key as usize - 48],
        65..=90 => LETTERS[key as usize - 65],
        112..=123 => EFFS[key as usize - 112],
        186 => 41,
        187 => 24,
        188 => 43,
        189 => 27,
        190 => 47,
        191 => 44,
        192 => 50,
        219 => 33,
        220 => 42,
        221 => 30,
        222 => 39,
        163 => 62,
        165 => 61,
        _ => return None,
    })
}

fn translated(held: &[u16], key: u16, terminal: bool) -> Option<(u16, u64)> {
    let (ctrl, shift, alt, win) = (held.contains(&17), held.contains(&16), held.contains(&18), held.contains(&91));
    let shifted = if shift { SHIFT } else { 0 };
    let special = match key {
        89 if ctrl && !terminal => (6, COMMAND | SHIFT),
        36 if ctrl => (126, COMMAND | shifted),
        35 if ctrl => (125, COMMAND | shifted),
        36 if held.is_empty() || shift => (123, COMMAND | shifted),
        35 if held.is_empty() || shift => (124, COMMAND | shifted),
        37 | 39 if ctrl => (code_of(key)?, OPTION | shifted),
        8 | 46 if ctrl => (code_of(key)?, OPTION),
        37 if alt => (33, COMMAND),
        39 if alt => (30, COMMAND),
        115 if alt => (13, COMMAND),
        116 if held.is_empty() => (15, COMMAND),
        122 if held.is_empty() => (3, COMMAND | CONTROL),
        44 => (20, COMMAND | SHIFT),
        67 | 86 if ctrl && shift && terminal => (code_of(key)?, COMMAND),
        _ => {
            let raw = key == 9 || terminal && (65..=90).contains(&key);
            let main = if !ctrl { 0 } else if raw { CONTROL } else { COMMAND };
            (code_of(key)?, main | shifted | if alt { OPTION } else { 0 } | if win { CONTROL } else { 0 })
        }
    };
    Some(special)
}

impl Chords {
    pub fn play(&mut self, keys: &[Key], terminal: bool) -> Vec<Stroke> {
        let mut made = Vec::with_capacity(keys.len());
        for key in keys {
            match *key {
                Key::Letter('\n' | '\r') => made.extend([true, false].map(|down| Stroke::Press { code: 36, down, flags: 0 })),
                Key::Letter('\t') => made.extend([true, false].map(|down| Stroke::Press { code: 48, down, flags: 0 })),
                Key::Letter(letter) => made.push(Stroke::Write(letter)),
                Key::Down(code @ (16..=18 | 91)) => {
                    self.held.push(code);
                    self.alone = code == 91 && self.held.len() == 1;
                }
                Key::Up(code @ (16..=18 | 91)) => {
                    self.held.retain(|held| *held != code);
                    if std::mem::take(&mut self.alone) {
                        made.extend([true, false].map(|down| Stroke::Press { code: 49, down, flags: COMMAND }));
                    }
                }
                Key::Down(code) | Key::Up(code) => {
                    self.alone = false;
                    made.extend(translated(&self.held, code, terminal).map(|(code, flags)| Stroke::Press { code, down: matches!(key, Key::Down(_)), flags }));
                }
            }
        }
        made
    }

    pub fn flags(&self) -> u64 {
        [(16, SHIFT), (17, COMMAND), (18, OPTION), (91, CONTROL)].iter().filter(|one| self.held.contains(&one.0)).map(|one| one.1).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(codes: &[u16], terminal: bool) -> Vec<(u16, u64)> {
        let keys: Vec<Key> = codes.iter().map(|code| Key::Down(*code)).chain(codes.iter().rev().map(|code| Key::Up(*code))).collect();
        let made = Chords::default().play(&keys, terminal);
        made.into_iter().filter_map(|one| if let Stroke::Press { code, down: true, flags } = one { Some((code, flags)) } else { None }).collect()
    }

    #[test]
    fn windows_shortcuts_become_mac_ones() {
        assert_eq!(pressed(&[17, 67], false), [(8, COMMAND)]);
        assert_eq!(pressed(&[17, 67], true), [(8, CONTROL)]);
        assert_eq!(pressed(&[17, 16, 67], true), [(8, COMMAND)]);
        assert_eq!(pressed(&[17, 16, 84], false), [(17, COMMAND | SHIFT)]);
        assert_eq!(pressed(&[17, 89], false), [(6, COMMAND | SHIFT)]);
        assert_eq!(pressed(&[17, 9], false), [(48, CONTROL)]);
        assert_eq!(pressed(&[18, 37], false), [(33, COMMAND)]);
        assert_eq!(pressed(&[18, 115], false), [(13, COMMAND)]);
        assert_eq!(pressed(&[17, 36], false), [(126, COMMAND)]);
        assert_eq!(pressed(&[36], false), [(123, COMMAND)]);
        assert_eq!(pressed(&[91], false), [(49, COMMAND)]);
        assert_eq!(pressed(&[116], false), [(15, COMMAND)]);
    }

    #[test]
    fn held_keys_carry_over_to_the_mouse() {
        let mut chords = Chords::default();
        assert!(chords.play(&[Key::Down(17), Key::Down(16)], false).is_empty());
        assert_eq!(chords.flags(), COMMAND | SHIFT);
        chords.play(&[Key::Up(16), Key::Up(17)], false);
        assert_eq!(chords.flags(), 0);
        assert_eq!(chords.play(&[Key::Letter('é'), Key::Letter('\n')], false).len(), 3);
    }
}
