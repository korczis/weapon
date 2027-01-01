//! What a witness signs: six lines that say how far a case stood. It is text, so that it can be read, and
//! signed with `ssh-keygen -Y sign`, so that anybody can verify it without a program of weapon.

/// The first line of a statement. Another number is another form, and one is not read as the other.
pub const FORM: &str = "weapon-checkpoint/1";

/// The namespace of the signature. A signature made for another purpose does not fit.
pub const NAMESPACE: &str = "weapon-checkpoint";

#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    /// The name of the witness, as the list of signers has it.
    pub by: String,
    pub case: String,
    /// How many lines the journal had, and the hash of the last one.
    pub lines: usize,
    pub head: String,
    /// When the witness signed, by its own clock.
    pub at: String,
}

pub fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A name that can stand on a command line and in a list of signers.
pub fn is_name(text: &str) -> bool {
    let known = |b: u8| b.is_ascii_alphanumeric() || b"._@-".contains(&b);
    !text.is_empty() && text.len() <= 100 && !text.starts_with('-') && text.bytes().all(known)
}

impl Statement {
    pub fn text(&self) -> String {
        let Self {
            by,
            case,
            lines,
            head,
            at,
        } = self;
        format!("{FORM}\nby {by}\ncase {case}\nlines {lines}\nhead {head}\nat {at}\n")
    }

    /// Read a statement. Only the text that [`Statement::text`] writes is one, so nothing can be said beside it.
    pub fn read(text: &str) -> Option<Self> {
        let mut rest = text.strip_prefix(FORM)?.strip_prefix('\n')?.split('\n');
        let mut field = |name: &str| {
            let told = rest.next()?.strip_prefix(name)?.strip_prefix(' ')?;
            Some(told.to_string())
        };
        let told = Self {
            by: field("by")?,
            case: field("case")?,
            lines: field("lines")?.parse().ok()?,
            head: field("head")?,
            at: field("at")?,
        };
        let sound = is_name(&told.by) && is_name(&told.case) && is_hash(&told.head);
        (sound && told.text() == text).then_some(told)
    }
}
