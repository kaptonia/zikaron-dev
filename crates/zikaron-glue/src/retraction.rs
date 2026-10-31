//! Retractions (law §6.8): one ledger withdraws a record it published.
//!
//! The app and the CLI both write retractions, so they write and read the same shape here: body [`SUBJECT`] (the
//! `entry_id` of a `history` entry in this ledger, either segment) and the optional [`NOTE_MD`]. A `zikaron/1`
//! entry of the open type `retraction` (the convention this program wrote before `zikaron/2` named the type)
//! reads the same way. Members beyond these two are data and change nothing (§6.10).
//!
//! Reading goes by position in the one ledger list (old segment first). A retraction pointing at an earlier, not
//! yet withdrawn `history` of this ledger withdraws it. A repeated withdrawal, a subject of another type, a
//! subject not in this ledger or not earlier reads as misfired with its reason ([`Invalid`]): the entry stays
//! legal (§11), only the withdrawal does not happen.
//!
//! Before writing, ask [`may_retract`]: the subject must be hex32, a `history` of this ledger, and not yet
//! withdrawn; otherwise it is refused by name ([`Invalid::token`]), so no writer produces a misfiring retraction.

use std::collections::BTreeMap;
use crate::book::{Entry, Kind};
use zikaron::json::Value;

/// The type literal (law §6.8).
pub const ENTRY_TYPE: &str = "retraction";

/// Body key naming the retracted entry.
pub const SUBJECT: &str = "subject";

/// Body key of the optional note (the same name as in the law §6.8 annotation body).
pub const NOTE_MD: &str = "note_md";

/// Build a retraction body. An empty `note_md` leaves the field out (it is optional).
pub fn body(subject: &str, note_md: &str) -> Value {
    let mut m = vec![(SUBJECT.to_string(), Value::Str(subject.to_string()))];
    let note = note_md.trim();
    if !note.is_empty() {
        m.push((NOTE_MD.to_string(), Value::Str(note.to_string())));
    }
    Value::Obj(m)
}

/// Whether a body is §6.8's: `subject` hex32, and `note_md` a string when present; members beyond these are
/// data (§6.10).
pub fn shape_ok(body: &Value) -> bool {
    let Value::Obj(m) = body else { return false };
    let subject = m.iter().any(|(k, v)| k == SUBJECT && matches!(v, Value::Str(s) if zikaron::hexfmt::is_hex32(s)));
    let note = m.iter().all(|(k, v)| k != NOTE_MD || matches!(v, Value::Str(_)));
    subject && note
}

/// Why a retraction is invalid, which is also why writing one is refused. Closed set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Invalid {
    /// The body is not §6.8's (subject missing or not hex32, note not a string).
    Shape,
    /// The subject is not in this ledger (another ledger's entry included).
    NotInLedger,
    /// The subject is not a work record (`history`).
    NotAWork,
    /// The subject was already deleted.
    Repeated,
}

impl Invalid {
    /// The refusal token; the CLI passes it on unchanged.
    pub fn token(self) -> &'static str {
        match self {
            Invalid::Shape => "E_RETRACT_SHAPE",
            Invalid::NotInLedger => "E_RETRACT_NOT_IN_LEDGER",
            Invalid::NotAWork => "E_RETRACT_NOT_A_WORK",
            Invalid::Repeated => "E_RETRACT_REPEATED",
        }
    }

    pub const ALL: [Invalid; 4] = [Invalid::Shape, Invalid::NotInLedger, Invalid::NotAWork, Invalid::Repeated];
}

/// The fields of a ledger entry the reading uses; the reading and writing rules use nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Entry id (`0x` plus 64 hex).
    pub id: String,
    /// Position in the one ledger list (old segment first, `crate::book::Ledger::entries`).
    pub pos: u64,
    /// The type as both laws' tables read it.
    pub kind: Kind,
    /// The type literal on the wire, unchanged.
    pub raw_type: String,
    /// The subject of a retraction; `None` for other entries.
    pub subject: Option<String>,
    /// Whether a retraction's body fits the convention; false for other entries.
    pub shape_ok: bool,
}

impl Line {
    /// Read the fields the reading needs from the entry at position `pos` of the one ledger list.
    pub fn at(pos: usize, e: &Entry) -> Line {
        let convention = is_retraction(e.kind, &e.entry_type);
        let subject = match &e.body {
            Value::Obj(m) if convention => m.iter().find(|(k, _)| k == SUBJECT).and_then(|(_, v)| match v {
                Value::Str(s) => Some(s.clone()),
                _ => None,
            }),
            _ => None,
        };
        Line {
            id: e.id_hex(),
            pos: pos as u64,
            kind: e.kind,
            raw_type: e.entry_type.clone(),
            subject,
            shape_ok: convention && shape_ok(&e.body),
        }
    }
}

/// Whether an entry is a retraction (law §6.8, or the `zikaron/1` open type of the same literal).
pub fn is_retraction(kind: Kind, _raw_type: &str) -> bool {
    kind == Kind::Retraction
}

/// The lines of a ledger's one list, in its order.
pub fn lines_of(entries: &[Entry]) -> Vec<Line> {
    entries.iter().enumerate().map(|(i, e)| Line::at(i, e)).collect()
}

/// A ledger as read by the convention.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// Withdrawn work records: `history` id to (retraction position, retraction id).
    pub deleted: BTreeMap<String, (u64, String)>,
    /// Retractions read as misfired: retraction id to (position, reason).
    pub invalid: BTreeMap<String, (u64, Invalid)>,
    /// How many retraction-type entries the ledger holds (valid and invalid).
    pub count: usize,
}

impl Reading {
    /// Whether a work record was deleted.
    pub fn is_deleted(&self, history_id: &str) -> bool {
        self.deleted.keys().any(|k| k.eq_ignore_ascii_case(history_id))
    }
}

/// Read a ledger. Row order does not matter; reading goes by ascending position (the first retraction counts,
/// later repeats misfire).
pub fn read(lines: &[Line]) -> Reading {
    let mut out = Reading::default();
    let mut ordered: Vec<&Line> = lines.iter().collect();
    ordered.sort_by_key(|l| l.pos);
    for r in ordered.iter().filter(|l| is_retraction(l.kind, &l.raw_type)) {
        out.count += 1;
        let verdict = match r.subject.as_deref() {
            None => Err(Invalid::Shape),
            Some(_) if !r.shape_ok => Err(Invalid::Shape),
            Some(s) => match lines.iter().find(|x| x.id.eq_ignore_ascii_case(s)) {
                None => Err(Invalid::NotInLedger),
                Some(x) if x.kind != Kind::History => Err(Invalid::NotAWork),
                // A retraction can only delete an earlier entry (the ledger only grows, so a later entry
                // cannot have been deleted by it).
                Some(x) if x.pos >= r.pos => Err(Invalid::NotInLedger),
                Some(x) if out.is_deleted(&x.id) => Err(Invalid::Repeated),
                Some(x) => Ok(x.id.clone()),
            },
        };
        match verdict {
            Ok(h) => {
                out.deleted.insert(h, (r.pos, r.id.clone()));
            }
            Err(why) => {
                out.invalid.insert(r.id.clone(), (r.pos, why));
            }
        }
    }
    out
}

/// The writing rule: whether this ledger can take a retraction of `subject` now. Returns the work record's id
/// (as spelled in the ledger) or the reason. The new entry follows the ledger head, so it points at an earlier
/// entry and a retraction that passes this rule always reads as valid.
pub fn may_retract(lines: &[Line], subject: &str) -> Result<String, Invalid> {
    let s = subject.trim();
    if !zikaron::hexfmt::is_hex32(s) {
        return Err(Invalid::Shape);
    }
    let Some(x) = lines.iter().find(|l| l.id.eq_ignore_ascii_case(s)) else {
        return Err(Invalid::NotInLedger);
    };
    if x.kind != Kind::History {
        return Err(Invalid::NotAWork);
    }
    if read(lines).is_deleted(&x.id) {
        return Err(Invalid::Repeated);
    }
    Ok(x.id.clone())
}

/// Whether a work is deleted in this ledger: `histories`, the ids of this ledger's records of it, are not none, and
/// every one is deleted. A work with no record here (someone else's, a relicense's upstream) is not deleted. The one
/// reading the double-sale and deleted-work gate of every road asks (`zikaron_seal::terms::may_grant`).
pub fn work_deleted(lines: &[Line], histories: &[String]) -> bool {
    let reading = read(lines);
    !histories.is_empty() && histories.iter().all(|h| reading.is_deleted(h))
}

/// The writing rule of a revocation (law §6.4): what this ledger revokes is a grant of this ledger. The law reads a
/// revocation naming anything else as a valid entry with a dangling reference, which never revokes what the writer
/// meant; every road that writes one asks this rule first, so none is written. Same form as
/// [`crate::retraction::may_retract`], over the same lines.
pub mod revocation {
    use crate::book::Kind;
    use super::Line;

    /// Why a revocation of `grant` is not written.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Invalid {
        /// No entry of this ledger (either segment) has that id.
        NotInLedger,
        /// The entry is not a grant.
        NotAGrant,
    }

    impl Invalid {
        pub fn token(self) -> &'static str {
            match self {
                Invalid::NotInLedger => "E_REVOKE_NOT_IN_LEDGER",
                Invalid::NotAGrant => "E_REVOKE_NOT_A_GRANT",
            }
        }

        pub const ALL: [Invalid; 2] = [Invalid::NotInLedger, Invalid::NotAGrant];
    }

    /// Whether this ledger can take a revocation of `grant` now: it names a grant of this ledger. Returns the grant's id
    /// as the ledger spells it, or the reason.
    pub fn may_revoke(lines: &[Line], grant: &str) -> Result<String, Invalid> {
        let g = grant.trim();
        let Some(x) = lines.iter().find(|l| l.id.eq_ignore_ascii_case(g)) else {
            return Err(Invalid::NotInLedger);
        };
        if x.kind != Kind::Grant {
            return Err(Invalid::NotAGrant);
        }
        Ok(x.id.clone())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn line(n: u8, kind: Kind) -> Line {
            Line { id: format!("0x{}", format!("{n:02x}").repeat(32)), pos: u64::from(n), kind, raw_type: kind.as_str().to_string(), subject: None, shape_ok: true }
        }

        /// A grant of this ledger is revoked; an id no entry has, and an entry that is not a grant, are refused by name.
        #[test]
        fn only_a_grant_of_this_ledger_is_revoked() {
            let lines = vec![line(1, Kind::Genesis), line(2, Kind::Grant)];
            assert_eq!(may_revoke(&lines, &lines[1].id.to_ascii_uppercase().replace("0X", "0x")), Ok(lines[1].id.clone()));
            assert_eq!(may_revoke(&lines, &format!("0x{}", "09".repeat(32))), Err(Invalid::NotInLedger));
            assert_eq!(may_revoke(&lines, &lines[0].id), Err(Invalid::NotAGrant));
        }
    }
}

/// The writing rule of an annotation's subject (law §6.7): an annotation that names an entry names one of this ledger
/// that may be named. The law reads a subject naming anything else as a valid entry with a dangling reference; every
/// road that writes one asks this rule first, so none is written. Same form as [`crate::retraction::may_retract`],
/// over the same lines. An annotation naming no entry is not asked about.
pub mod annotation {
    use super::Line;

    /// Why an annotation naming `subject` is not written.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Invalid {
        /// Not `0x` and 64 hex digits.
        Shape,
        /// No entry of this ledger (either segment) has that id.
        NotInLedger,
        /// The entry is shown and never named (`crate::book::Kind::may_be_named`).
        NotATarget,
    }

    impl Invalid {
        pub fn token(self) -> &'static str {
            match self {
                Invalid::Shape => "E_NAME_SHAPE",
                Invalid::NotInLedger => "E_NAME_NOT_IN_LEDGER",
                Invalid::NotATarget => "E_NAME_NOT_A_TARGET",
            }
        }

        pub const ALL: [Invalid; 3] = [Invalid::Shape, Invalid::NotInLedger, Invalid::NotATarget];
    }

    /// Whether this ledger can take an annotation naming `subject` now. Returns the entry's id as the ledger spells it,
    /// or the reason.
    pub fn may_name(lines: &[Line], subject: &str) -> Result<String, Invalid> {
        let s = subject.trim();
        if !zikaron::hexfmt::is_hex32(s) {
            return Err(Invalid::Shape);
        }
        let Some(x) = lines.iter().find(|l| l.id.eq_ignore_ascii_case(s)) else {
            return Err(Invalid::NotInLedger);
        };
        if !x.kind.may_be_named() {
            return Err(Invalid::NotATarget);
        }
        Ok(x.id.clone())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::book::Kind;

        fn line(n: u8, kind: Kind) -> Line {
            Line { id: format!("0x{}", format!("{n:02x}").repeat(32)), pos: u64::from(n), kind, raw_type: kind.as_str().to_string(), subject: None, shape_ok: true }
        }

        /// An entry of this ledger that may be named is named; a subject of another shape, one no entry has, and an
        /// entry that is never named, are refused by name.
        #[test]
        fn only_an_entry_of_this_ledger_is_named() {
            let lines = vec![line(1, Kind::Genesis), line(2, Kind::History)];
            assert_eq!(may_name(&lines, &lines[1].id), Ok(lines[1].id.clone()));
            assert_eq!(may_name(&lines, "0x12"), Err(Invalid::Shape));
            assert_eq!(may_name(&lines, &format!("0x{}", "09".repeat(32))), Err(Invalid::NotInLedger));
            let lines = vec![line(3, Kind::Adoption)];
            assert_eq!(may_name(&lines, &lines[0].id), Err(Invalid::NotATarget));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(n: u8) -> String {
        format!("0x{}", format!("{n:02x}").repeat(32))
    }

    fn line(pos: u64, kind: Kind, raw: &str, id: &str, subject: Option<&str>) -> Line {
        let convention = is_retraction(kind, raw);
        Line {
            id: id.to_string(),
            pos,
            kind,
            raw_type: raw.to_string(),
            subject: subject.map(str::to_string),
            shape_ok: convention && subject.map(zikaron::hexfmt::is_hex32).unwrap_or(false),
        }
    }

    /// Each of the four refusals fires; a valid subject returns the ledger's spelling, and the resulting
    /// retraction reads as valid.
    #[test]
    fn the_production_law_refuses_every_shape_the_reading_would_call_invalid() {
        let mut lines = vec![
            line(0, Kind::Genesis, Kind::Genesis.as_str(), &h(1), None),
            line(1, Kind::History, Kind::History.as_str(), &h(2), None),
            line(2, Kind::History, Kind::History.as_str(), &h(3), None),
            line(3, Kind::Retraction, ENTRY_TYPE, &h(4), Some(&h(2))),
        ];
        assert_eq!(may_retract(&lines, "0x12"), Err(Invalid::Shape));
        assert_eq!(may_retract(&lines, ""), Err(Invalid::Shape));
        assert_eq!(may_retract(&lines, &h(9)), Err(Invalid::NotInLedger));
        assert_eq!(may_retract(&lines, &h(1)), Err(Invalid::NotAWork));
        assert_eq!(may_retract(&lines, &h(2)), Err(Invalid::Repeated));
        let upper = h(3).to_uppercase().replacen("0X", "0x", 1);
        assert_eq!(may_retract(&lines, &upper), Ok(h(3)));
        lines.push(line(4, Kind::Retraction, ENTRY_TYPE, &h(5), Some(&h(3))));
        let r = read(&lines);
        assert!(r.is_deleted(&h(3)) && r.invalid.is_empty(), "过了产出律的删除读作有效");
    }

    #[test]
    fn the_body_shape_is_closed_and_every_refusal_has_its_own_token() {
        assert!(shape_ok(&body(&h(2), "")));
        assert!(shape_ok(&body(&h(2), "写错了")));
        assert!(!shape_ok(&Value::Obj(vec![(SUBJECT.into(), Value::Str("0x12".into()))])));
        assert!(shape_ok(&Value::Obj(vec![(SUBJECT.into(), Value::Str(h(2))), ("extra".into(), Value::Int(1))])), "多余成员是数据(§6.10)");
        assert!(!shape_ok(&Value::Obj(vec![(SUBJECT.into(), Value::Str(h(2))), (NOTE_MD.into(), Value::Int(1))])));
        let mut tokens: Vec<&str> = Invalid::ALL.iter().map(|x| x.token()).collect();
        tokens.sort_unstable();
        tokens.dedup();
        assert_eq!(tokens.len(), Invalid::ALL.len());
    }
}
