//! How well a line is known, and when to practise it again. The gaps grow each time it goes well.

use serde::{Deserialize, Serialize};

/// Days until the next practice, by how many times running the line went well.
const GAPS: [u64; 6] = [1, 2, 5, 12, 30, 75];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// Times running that the line was played without a slip, at most one a gap.
    pub streak: usize,
    /// The day to practise it again, counted from 1970.
    pub due: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    New,
    /// Practised, but not yet without a slip.
    Learning,
    Known,
    /// Time to practise it again.
    Due,
}

impl Memory {
    pub fn practised(old: Option<Self>, slips: u32, today: u64) -> Self {
        let streak = match old {
            _ if slips > 0 => 0,
            // Practising early is fine, but it does not show that the line has stuck.
            Some(old) if old.streak > 0 && today < old.due => return old,
            Some(old) => old.streak + 1,
            None => 1,
        };
        Self { streak, due: today + GAPS[streak.min(GAPS.len() - 1)] }
    }

    pub fn state(memory: Option<Self>, today: u64) -> State {
        match memory {
            None => State::New,
            Some(m) if today >= m.due => State::Due,
            Some(m) if m.streak == 0 => State::Learning,
            Some(_) => State::Known,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_grow_with_clean_runs_and_a_slip_starts_again() {
        let first = Memory::practised(None, 0, 100);
        assert_eq!(first, Memory { streak: 1, due: 102 });
        assert_eq!(Memory::practised(Some(first), 0, 100), first);
        let second = Memory::practised(Some(first), 0, 102);
        assert_eq!(second, Memory { streak: 2, due: 107 });
        assert_eq!(Memory::practised(Some(second), 1, 103), Memory { streak: 0, due: 104 });
        assert_eq!(Memory::practised(Some(Memory { streak: 40, due: 9 }), 0, 100).due, 175);
    }

    #[test]
    fn a_line_goes_from_new_to_known_to_due() {
        let known = Some(Memory { streak: 1, due: 102 });
        assert_eq!(Memory::state(None, 100), State::New);
        assert_eq!(Memory::state(Some(Memory { streak: 0, due: 101 }), 100), State::Learning);
        assert_eq!(Memory::state(known, 101), State::Known);
        assert_eq!(Memory::state(known, 102), State::Due);
    }
}
