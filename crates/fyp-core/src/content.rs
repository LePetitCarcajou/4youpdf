//! Content streams (ISO 32000-2, 7.8.2), read only: which resources a page
//! description names (ISO 32000-2, 7.8.3). Nothing is drawn, no text is extracted and no
//! content is ever written again.
//!
//! The one question answered is "may this name be removed from the resource
//! dictionary?", and a wrong yes would damage a page. So the reading leans
//! one way:
//!
//! - a name counts as used as soon as an operator that takes one may read
//!   it, sound operands or not;
//! - content that cannot be followed to its end with certainty (a string
//!   that never closes, an inline image whose end is unclear) is said to be
//!   so ([`Uses::certain`]), and the caller must then keep everything.
//!
//! Other readers do not agree on where a damaged content goes on; that is
//! why it is reported rather than repaired.

use std::collections::{BTreeSet, VecDeque};

use crate::lexer::{is_delimiter, is_whitespace, Lexer, Token};
use crate::object::Name;
use crate::parser::find;

/// The entries of a resource dictionary that content names (ISO 32000-2,
/// 7.8.3, table 34).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// `/ExtGState`, named by `gs`.
    ExtGState,
    /// `/ColorSpace`, named by `cs`, `CS` and inline images.
    ColorSpace,
    /// `/Pattern`, named by `scn` and `SCN`.
    Pattern,
    /// `/Shading`, named by `sh`.
    Shading,
    /// `/XObject`, named by `Do`.
    XObject,
    /// `/Font`, named by `Tf`.
    Font,
    /// `/Properties`, named by `BDC` and `DP`.
    Properties,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Kind; 7] = [
        Kind::ExtGState,
        Kind::ColorSpace,
        Kind::Pattern,
        Kind::Shading,
        Kind::XObject,
        Kind::Font,
        Kind::Properties,
    ];

    /// The key of the resource dictionary, without its slash.
    pub fn key(self) -> &'static str {
        match self {
            Kind::ExtGState => "ExtGState",
            Kind::ColorSpace => "ColorSpace",
            Kind::Pattern => "Pattern",
            Kind::Shading => "Shading",
            Kind::XObject => "XObject",
            Kind::Font => "Font",
            Kind::Properties => "Properties",
        }
    }
}

/// What a content stream names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uses {
    /// The resources named, each once.
    pub names: BTreeSet<(Kind, Name)>,
    /// Whether the content was followed to its end. When not, `names` may
    /// lack some.
    pub certain: bool,
}

/// The resources that the decoded content stream `data` names. `most` bounds
/// how many different ones are kept: past it, the result is not certain.
pub fn uses(data: &[u8], most: usize) -> Uses {
    let mut reader = Reader {
        lexer: Lexer::new(data),
        data,
        operands: VecDeque::new(),
        ends_with_name: false,
        depth: 0,
        names: BTreeSet::new(),
        other_end: None,
    };
    let certain = reader.run(most).is_ok();
    Uses {
        names: reader.names,
        certain,
    }
}

/// Most operands remembered before their operator. No operator takes more
/// than the 33 of `scn` (ISO 32000-2, 8.6.8), and readers count from the operator back.
const MAX_OPERANDS: usize = 64;

/// How many bytes after the `EI` of an inline image must look like content
/// for it to be the end of the image. The same number as pdf.js.
const LOOK_AHEAD: usize = 15;

/// The operators that name a resource, for [`Reader::operator`].
const NAMING: [&[u8]; 9] = [
    b"Do", b"Tf", b"gs", b"cs", b"CS", b"SCN", b"scn", b"sh", b"BDC",
];

/// The content cannot be followed any further with certainty.
struct Lost;

struct Reader<'a> {
    lexer: Lexer<'a>,
    data: &'a [u8],
    /// The names among the last operands, those inside an array or a
    /// dictionary apart.
    operands: VecDeque<Name>,
    /// Whether the last operand is one of them.
    ends_with_name: bool,
    /// How many arrays and dictionaries are open.
    depth: usize,
    names: BTreeSet<(Kind, Name)>,
    /// After an inline image, where the next `EI` is that could have been
    /// its end instead.
    other_end: Option<usize>,
}

impl Reader<'_> {
    fn run(&mut self, most: usize) -> Result<(), Lost> {
        loop {
            match self.token()? {
                Token::Eof if self.depth == 0 => return Ok(()),
                Token::Eof => return Err(Lost),
                Token::ArrayOpen | Token::DictOpen => self.depth += 1,
                Token::ArrayClose | Token::DictClose => {
                    self.depth = self.depth.saturating_sub(1);
                    self.ends_with_name = false;
                }
                Token::Name(name) if self.depth == 0 => {
                    if self.operands.len() == MAX_OPERANDS {
                        self.operands.pop_front();
                    }
                    self.operands.push_back(Name(name));
                    self.ends_with_name = true;
                }
                Token::Keyword(word) => match word.as_slice() {
                    b"true" | b"false" | b"null" => self.ends_with_name = false,
                    // An operator inside an array or a dictionary: one of
                    // them was never closed.
                    _ if self.depth > 0 => return Err(Lost),
                    b"BI" => self.inline_image()?,
                    // The end of an image that was not seen to begin, or
                    // was taken to end before.
                    b"EI" => return Err(Lost),
                    operator => self.operator(operator)?,
                },
                _ => self.ends_with_name = false,
            }
            if self.names.len() > most {
                return Err(Lost);
            }
        }
    }

    /// The next token. A number is never an obstacle: readers differ on the
    /// value of `-` or `1.2.3`, not on where it stops. An operator glued to
    /// the number before it (`12Tf`), which some readers accept, is read.
    fn token(&mut self) -> Result<Token, Lost> {
        let token = self.any_token()?;
        // A string or a comment hides the other end: had the image gone on
        // until there, what is hidden would be content.
        match self.other_end {
            Some(end) if end < self.lexer.pos() && token != Token::Keyword(b"EI".to_vec()) => {
                Err(Lost)
            }
            _ => Ok(token),
        }
    }

    fn any_token(&mut self) -> Result<Token, Lost> {
        self.lexer.skip_whitespace_and_comments();
        let start = self.lexer.pos();
        let in_number = |b: &u8| matches!(b, b'+' | b'-' | b'.' | b'0'..=b'9');
        let is_number = self.data.get(start).is_some_and(in_number);
        let token = self.lexer.next_token();
        if !is_number {
            return token.map_err(|_| Lost);
        }
        let text = self.data.get(start..self.lexer.pos()).unwrap_or_default();
        let digits = text.iter().take_while(|b| in_number(b)).count();
        Ok(match text.get(digits..) {
            Some(glued @ (b"Tf" | b"scn" | b"SCN" | b"BI")) => {
                self.ends_with_name = false;
                Token::Keyword(glued.to_vec())
            }
            _ => Token::Integer(0),
        })
    }

    /// Note what `operator` names among its operands (ISO 32000-2, 7.8.2, annex A).
    fn operator(&mut self, operator: &[u8]) -> Result<(), Lost> {
        let kind = match operator {
            b"Do" => Some(Kind::XObject),
            b"Tf" => Some(Kind::Font),
            b"gs" => Some(Kind::ExtGState),
            b"cs" | b"CS" => Some(Kind::ColorSpace),
            b"scn" | b"SCN" => Some(Kind::Pattern),
            b"sh" => Some(Kind::Shading),
            // The first operand is the tag; the second one is a name or a
            // dictionary written in place (ISO 32000-2, 14.6.2).
            b"BDC" | b"DP" => {
                let last = self.operands.pop_back();
                if self.ends_with_name {
                    self.names.extend(last.map(|name| (Kind::Properties, name)));
                }
                None
            }
            // Two operators with nothing between them (`/X DoQ`): some
            // readers part them.
            _ if self.ends_with_name && NAMING.iter().any(|known| operator.starts_with(known)) => {
                return Err(Lost);
            }
            _ => None,
        };
        if let Some(kind) = kind {
            self.names
                .extend(self.operands.drain(..).map(|name| (kind, name)));
        }
        self.operands.clear();
        self.ends_with_name = false;
        Ok(())
    }

    /// An inline image, after its `BI` (ISO 32000-2, 8.9.7): the colour spaces its
    /// dictionary names, then its data, passed over.
    fn inline_image(&mut self) -> Result<(), Lost> {
        self.operands.clear();
        self.ends_with_name = false;
        let mut key: Option<Vec<u8>> = None;
        let mut depth = 0usize;
        let mut first_filter: Option<Vec<u8>> = None;
        loop {
            match self.token()? {
                Token::Eof => return Err(Lost),
                Token::Keyword(word) => match word.as_slice() {
                    b"ID" if depth == 0 => break,
                    b"true" | b"false" | b"null" => {}
                    _ => return Err(Lost),
                },
                Token::ArrayOpen | Token::DictOpen => {
                    depth += 1;
                    continue;
                }
                Token::ArrayClose | Token::DictClose => depth = depth.saturating_sub(1),
                Token::Name(name) => match key.as_deref() {
                    None => {
                        key = Some(name);
                        continue;
                    }
                    Some(b"CS" | b"ColorSpace") => {
                        self.names.insert((Kind::ColorSpace, Name(name)));
                    }
                    Some(b"F" | b"Filter") => {
                        first_filter.get_or_insert(name);
                    }
                    Some(_) => {}
                },
                _ => {}
            }
            if depth == 0 {
                key = None;
            }
        }
        let other = self.other_end.take();
        // One white space, then the data.
        let mut at = self.lexer.pos().saturating_add(1);
        let mark: &[u8] = match first_filter.as_deref() {
            Some(b"A85" | b"ASCII85Decode") => b"~>",
            Some(b"AHx" | b"ASCIIHexDecode") => b">",
            _ => b"",
        };
        // Encoded as text, the data may hold `EI` like any letters, and
        // says where it ends.
        if !mark.is_empty() {
            let rest = self.data.get(at..).unwrap_or_default();
            at += find(rest, mark).ok_or(Lost)? + mark.len();
        }
        at = self.image_end(at).ok_or(Lost)?;
        // What follows is content, or these were bytes of the image. In the
        // second case the image goes on, but a reader that thinks otherwise
        // draws something else: not certain.
        let after = self.data.get(at..).unwrap_or_default();
        let is_text = |b: &u8| *b != 0 && (is_whitespace(*b) || (0x20..0x7F).contains(b));
        if !after.iter().take(LOOK_AHEAD).all(is_text) {
            return Err(Lost);
        }
        // The other end of the image before may lie in what was just passed
        // over: this one would then be bytes of the first.
        if other.is_some_and(|other| other + 2 < at) {
            return Err(Lost);
        }
        self.other_end = self.image_end(at).map(|end| end - 2);
        self.lexer.seek(at);
        Ok(())
    }

    /// The first place from `at` on that an `EI` standing as a word ends.
    fn image_end(&self, mut at: usize) -> Option<usize> {
        loop {
            at += find(self.data.get(at..)?, b"EI")? + 2;
            match self.data.get(at) {
                Some(&next) if !is_whitespace(next) && !is_delimiter(next) => {}
                _ => return Some(at),
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn named(content: &[u8]) -> (Vec<String>, bool) {
        let found = uses(content, 1000);
        let names = found
            .names
            .iter()
            .map(|(kind, name)| format!("{}/{}", kind.key(), name.as_str_lossy()));
        (names.collect(), found.certain)
    }

    #[track_caller]
    fn check(content: &[u8], names: &[&str], certain: bool) {
        let expected = (names.iter().map(|n| (*n).to_string()).collect(), certain);
        assert_eq!(
            named(content),
            expected,
            "{}",
            String::from_utf8_lossy(content)
        );
    }

    #[test]
    fn operators_name_their_resources() {
        check(b"", &[], true);
        check(
            b"/G gs /C cs /D CS 1 0 0 /P scn /Q SCN /S sh /X Do BT /F 12 Tf ET",
            &[
                "ExtGState/G",
                "ColorSpace/C",
                "ColorSpace/D",
                "Pattern/P",
                "Pattern/Q",
                "Shading/S",
                "XObject/X",
                "Font/F",
            ],
            true,
        );
        check(b".5 .2 1 scn 3 0 0 SCN", &[], true);
        check(
            b"/OC /M BDC /T << /MCID 0 /X /Y >> BDC /T /N DP /T /N MP",
            &["Properties/M", "Properties/N"],
            true,
        );
        // Two spellings of one name, and a name of its own.
        check(
            b"/F1 Do /F#31 Do /F#2331 Do",
            &["XObject/F#31", "XObject/F1"],
            true,
        );
    }

    #[test]
    fn operators_glued_to_what_precedes_are_read() {
        check(
            b"/F 12Tf/X Do(a)Tj/Y Do",
            &["XObject/X", "XObject/Y", "Font/F"],
            true,
        );
        check(b"1 0 0 1 0 0cm/X Do - 1.2.3 -- m", &["XObject/X"], true);
    }

    #[test]
    fn text_comments_and_arrays_name_nothing() {
        check(
            b"(/X Do \\) (/Y Do)) Tj % /Z Do\n<2F58> Tj [(/X Do) /Y] TJ",
            &[],
            true,
        );
    }

    #[test]
    fn inline_images_are_passed_over() {
        check(
            b"BI /W 8 /H 1 /CS /RGB ID /X Do xEIy EI Q /Y Do",
            &["ColorSpace/RGB", "XObject/Y"],
            true,
        );
        check(
            b"BI /CS [/Indexed /Base 1 <00FF>] ID ab\nEI",
            &["ColorSpace/Base", "ColorSpace/Indexed"],
            true,
        );
        // No white space before `EI`, binary data, two images.
        check(
            b"BI ID \x80\x81EI Q BI /W 1 /H 1 ID \0EI /X Do",
            &["XObject/X"],
            true,
        );
        // Encoded as text, where `EI` may be anywhere.
        check(
            b"BI /F [/A85 /Fl] ID ab EI /X Do ~> EI /Y Do",
            &["XObject/Y"],
            true,
        );
        check(
            b"BI /F /AHx /DP << /K 1 >> ID 00> EI /Y Do",
            &["XObject/Y"],
            true,
        );
    }

    #[test]
    fn what_cannot_be_followed_is_said() {
        for content in [
            &b"(open"[..],
            b"<00",
            b"<zz> Tj",
            b"[1 2",
            b"<< /A 1 cm",
            b") Tj",
            b"> Tj",
            b"BI /W 1",
            b"BI /W 1 Q",
            b"BI ID abc",
            b"BI ID ab EI \xFF\xFE EI Q",
            b"BI /F /A85 ID ab EI Q",
            b"q EI Q",
            b"/X DoQ",
            b"/G gsq /X Do",
            b"/P scnf",
            // An end hidden from a reader that knows the size of the image.
            b"BI /W 40 ID ab EI %cccccccccccccccccccccc EI /K Do",
            b"BI /W 40 ID ab EI BI /W 1 /F /A85 ID cc EI /K Do ~> EI",
            b"BI /W 40 ID ab EI BI /W 1 /F /AHx ID cc EI /K Do > EI",
            b"BI /W 40 ID ab EI (ccccccccccccccccccccc EI /K Do) Tj",
        ] {
            assert!(!named(content).1, "{}", String::from_utf8_lossy(content));
        }
    }

    #[test]
    fn the_names_kept_are_bounded() {
        let many: String = (0..100).map(|i| format!("/N{i} gs ")).collect();
        assert!(uses(many.as_bytes(), 100).certain);
        let found = uses(many.as_bytes(), 10);
        assert!(!found.certain && found.names.len() <= 10 + MAX_OPERANDS);
        // Operands without an operator are not kept without end.
        let operands = "/A".repeat(1000) + " gs";
        assert_eq!(uses(operands.as_bytes(), 1000).names.len(), 1);
    }
}
