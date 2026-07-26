use std::fmt;

use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::TranscriptStatus;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PiiCategory {
    PhoneNumber,
    ChineseNationalId,
    BankCardNumber,
    DetailedAddress,
    EmailAddress,
    ThirdPartyName,
}

impl PiiCategory {
    pub(crate) const fn replacement(self) -> &'static str {
        match self {
            Self::PhoneNumber => "[PHONE]",
            Self::ChineseNationalId => "[CHINESE_NATIONAL_ID]",
            Self::BankCardNumber => "[BANK_CARD]",
            Self::DetailedAddress => "[DETAILED_ADDRESS]",
            Self::EmailAddress => "[EMAIL]",
            Self::ThirdPartyName => "[THIRD_PARTY_NAME]",
        }
    }

    pub(crate) const fn priority(self) -> u8 {
        match self {
            Self::DetailedAddress => 100,
            Self::ChineseNationalId => 90,
            Self::BankCardNumber => 80,
            Self::PhoneNumber => 70,
            Self::EmailAddress => 60,
            Self::ThirdPartyName => 50,
        }
    }

    pub(crate) const fn aad_tag(self) -> u8 {
        match self {
            Self::PhoneNumber => 1,
            Self::ChineseNationalId => 2,
            Self::BankCardNumber => 3,
            Self::DetailedAddress => 4,
            Self::EmailAddress => 5,
            Self::ThirdPartyName => 6,
        }
    }

    pub(crate) const fn from_aad_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::PhoneNumber),
            2 => Some(Self::ChineseNationalId),
            3 => Some(Self::BankCardNumber),
            4 => Some(Self::DetailedAddress),
            5 => Some(Self::EmailAddress),
            6 => Some(Self::ThirdPartyName),
            _ => None,
        }
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct RestrictedRawCiphertext {
    bytes: Zeroizing<Vec<u8>>,
}

impl RestrictedRawCiphertext {
    pub(crate) fn new(bytes: Zeroizing<Vec<u8>>) -> Self {
        Self { bytes }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn corrupt_for_test(&mut self) {
        if let Some(last) = self.bytes.last_mut() {
            *last ^= 1;
        }
    }
}

impl Zeroize for RestrictedRawCiphertext {
    fn zeroize(&mut self) {
        self.bytes.zeroize();
    }
}

impl ZeroizeOnDrop for RestrictedRawCiphertext {}

impl Drop for RestrictedRawCiphertext {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl fmt::Debug for RestrictedRawCiphertext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RestrictedRawCiphertext(REDACTED)")
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct RedactionFinding {
    pub finding_id: Uuid,
    pub category: PiiCategory,
    pub start_byte: usize,
    pub end_byte: usize,
    pub replacement: String,
    pub raw_value_ciphertext: RestrictedRawCiphertext,
    pub review_status: TranscriptStatus,
}

impl fmt::Debug for RedactionFinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RedactionFinding")
            .field("finding_id", &self.finding_id)
            .field("category", &self.category)
            .field("start_byte", &self.start_byte)
            .field("end_byte", &self.end_byte)
            .field("replacement", &self.replacement)
            .field("raw_value_ciphertext", &"REDACTED")
            .field("review_status", &self.review_status)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FindingRange {
    pub(crate) category: PiiCategory,
    pub(crate) start_byte: usize,
    pub(crate) end_byte: usize,
}

pub(crate) fn detect_ranges(text: &str, limit: usize) -> Result<Vec<FindingRange>, ()> {
    let mut candidates = Vec::new();
    detect_numeric(text, &mut candidates, limit)?;
    detect_emails(text, &mut candidates, limit)?;
    detect_addresses(text, &mut candidates, limit)?;
    detect_third_party_names(text, &mut candidates, limit)?;

    candidates.sort_by(|left, right| {
        right
            .category
            .priority()
            .cmp(&left.category.priority())
            .then(left.start_byte.cmp(&right.start_byte))
            .then(right.end_byte.cmp(&left.end_byte))
    });
    let mut selected = Vec::new();
    for candidate in candidates {
        if selected.iter().all(|existing: &FindingRange| {
            candidate.end_byte <= existing.start_byte || candidate.start_byte >= existing.end_byte
        }) {
            selected.push(candidate);
            if selected.len() > limit {
                return Err(());
            }
        }
    }
    selected.sort_by_key(|range| range.start_byte);
    Ok(selected)
}

fn detect_numeric(text: &str, candidates: &mut Vec<FindingRange>, limit: usize) -> Result<(), ()> {
    let chars = text.char_indices().collect::<Vec<_>>();
    let mut index = 0;
    while index < chars.len() {
        if digit_value(chars[index].1).is_none() {
            index += 1;
            continue;
        }
        let start_index = index;
        let mut digits = Vec::new();
        while index < chars.len() {
            if let Some(digit) = digit_value(chars[index].1) {
                digits.push(digit);
                index += 1;
            } else {
                break;
            }
        }
        let mut national_id_end = index;
        let check = chars
            .get(index)
            .and_then(|(_, value)| id_check_value(*value));
        if check.is_some() {
            national_id_end += 1;
        }
        let start_byte = chars[start_index].0;
        let digit_end_byte = byte_end(text, &chars, index);

        if digits.len() == 17 && check.is_some_and(|value| valid_national_id(&digits, value)) {
            push_candidate(
                candidates,
                FindingRange {
                    category: PiiCategory::ChineseNationalId,
                    start_byte,
                    end_byte: byte_end(text, &chars, national_id_end),
                },
                limit,
            )?;
            index = national_id_end;
        } else if digits.len() == 18 && valid_national_id(&digits[..17], digits[17]) {
            push_candidate(
                candidates,
                FindingRange {
                    category: PiiCategory::ChineseNationalId,
                    start_byte,
                    end_byte: digit_end_byte,
                },
                limit,
            )?;
        } else if (16..=19).contains(&digits.len()) && luhn_valid(&digits) {
            push_candidate(
                candidates,
                FindingRange {
                    category: PiiCategory::BankCardNumber,
                    start_byte,
                    end_byte: digit_end_byte,
                },
                limit,
            )?;
        } else if digits.len() == 11 && digits[0] == 1 && (3..=9).contains(&digits[1]) {
            push_candidate(
                candidates,
                FindingRange {
                    category: PiiCategory::PhoneNumber,
                    start_byte,
                    end_byte: digit_end_byte,
                },
                limit,
            )?;
        }
    }
    Ok(())
}

fn detect_emails(text: &str, candidates: &mut Vec<FindingRange>, limit: usize) -> Result<(), ()> {
    let bytes = text.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        if *byte != b'@' {
            continue;
        }
        let mut start = at;
        while start > 0 && is_email_local(bytes[start - 1]) {
            start -= 1;
        }
        let mut end = at + 1;
        while end < bytes.len() && is_email_domain(bytes[end]) {
            end += 1;
        }
        if start == at || end == at + 1 || !valid_email_domain(&bytes[at + 1..end]) {
            continue;
        }
        push_candidate(
            candidates,
            FindingRange {
                category: PiiCategory::EmailAddress,
                start_byte: start,
                end_byte: end,
            },
            limit,
        )?;
    }
    Ok(())
}

fn detect_addresses(
    text: &str,
    candidates: &mut Vec<FindingRange>,
    limit: usize,
) -> Result<(), ()> {
    const MARKERS: [&str; 4] = ["住址", "地址", "住在", "家在"];
    for marker in MARKERS {
        for (marker_start, _) in text.match_indices(marker) {
            let start = marker_start + marker.len();
            let tail = &text[start..];
            let Some(relative_end) = tail.find('号') else {
                continue;
            };
            let base_end = start + relative_end + '号'.len_utf8();
            let end = extend_precise_address_suffix(text, base_end);
            if end - start > 128 {
                continue;
            }
            let candidate = &text[start..end];
            let has_street = candidate
                .chars()
                .any(|value| matches!(value, '路' | '街' | '巷' | '道'));
            let has_number = candidate.chars().any(|value| digit_value(value).is_some());
            let safe_segment = !candidate
                .chars()
                .any(|value| matches!(value, '，' | ',' | '。' | ';' | '；' | '\n' | '\r'));
            if has_street && has_number && safe_segment {
                push_candidate(
                    candidates,
                    FindingRange {
                        category: PiiCategory::DetailedAddress,
                        start_byte: start,
                        end_byte: end,
                    },
                    limit,
                )?;
            }
        }
    }
    Ok(())
}

fn extend_precise_address_suffix(text: &str, mut end: usize) -> usize {
    if text[end..].starts_with('楼') {
        end += '楼'.len_utf8();
    } else if let Some(length) =
        numbered_suffix_length(&text[end..], &["号楼", "栋", "幢", "座", "楼"])
    {
        end += length;
    }
    for tokens in [&["单元"][..], &["室"][..]] {
        if let Some(length) = numbered_suffix_length(&text[end..], tokens) {
            end += length;
        }
    }
    end
}

fn numbered_suffix_length(text: &str, tokens: &[&str]) -> Option<usize> {
    let mut digit_end = 0;
    for (offset, value) in text.char_indices() {
        if digit_value(value).is_none() {
            break;
        }
        digit_end = offset + value.len_utf8();
    }
    if digit_end == 0 {
        return None;
    }
    tokens
        .iter()
        .find(|token| text[digit_end..].starts_with(**token))
        .map(|token| digit_end + token.len())
}

fn detect_third_party_names(
    text: &str,
    candidates: &mut Vec<FindingRange>,
    limit: usize,
) -> Result<(), ()> {
    const MARKERS: [&str; 7] = [
        "我的邻居",
        "我的女儿",
        "我的儿子",
        "我的朋友",
        "我朋友",
        "邻居",
        "照护员",
    ];
    for marker in MARKERS {
        for (marker_start, _) in text.match_indices(marker) {
            let start = marker_start + marker.len();
            let tail = &text[start..];
            let mut end = start;
            for (offset, value) in tail.char_indices().take(4) {
                if !is_cjk_name_char(value) || matches!(value, '说' | '来' | '在') {
                    break;
                }
                end = start + offset + value.len_utf8();
            }
            let count = text[start..end].chars().count();
            let followed_by_context = text[end..].starts_with('说')
                || text[end..].starts_with('来')
                || text[end..].starts_with('在');
            if (2..=4).contains(&count) && followed_by_context {
                push_candidate(
                    candidates,
                    FindingRange {
                        category: PiiCategory::ThirdPartyName,
                        start_byte: start,
                        end_byte: end,
                    },
                    limit,
                )?;
            }
        }
    }
    Ok(())
}

fn push_candidate(
    candidates: &mut Vec<FindingRange>,
    candidate: FindingRange,
    limit: usize,
) -> Result<(), ()> {
    candidates.push(candidate);
    if candidates.len() > limit.saturating_mul(4).max(limit + 1) {
        Err(())
    } else {
        Ok(())
    }
}

fn byte_end(text: &str, chars: &[(usize, char)], index: usize) -> usize {
    chars.get(index).map_or(text.len(), |(offset, _)| *offset)
}

fn digit_value(value: char) -> Option<u8> {
    match value {
        '0'..='9' => Some(value as u8 - b'0'),
        '０'..='９' => Some((value as u32 - '０' as u32) as u8),
        _ => None,
    }
}

fn id_check_value(value: char) -> Option<u8> {
    digit_value(value).or(match value {
        'X' | 'x' | 'Ｘ' | 'ｘ' => Some(10),
        _ => None,
    })
}

fn valid_national_id(digits: &[u8], check: u8) -> bool {
    const WEIGHTS: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    const CHECKS: [u8; 11] = [1, 0, 10, 9, 8, 7, 6, 5, 4, 3, 2];
    digits.len() == 17
        && digits
            .iter()
            .zip(WEIGHTS)
            .map(|(digit, weight)| u32::from(*digit) * weight)
            .sum::<u32>()
            % 11
            < 11
        && CHECKS[(digits
            .iter()
            .zip(WEIGHTS)
            .map(|(digit, weight)| u32::from(*digit) * weight)
            .sum::<u32>()
            % 11) as usize]
            == check
}

fn luhn_valid(digits: &[u8]) -> bool {
    let parity = digits.len() % 2;
    digits
        .iter()
        .enumerate()
        .map(|(index, digit)| {
            let mut value = u32::from(*digit);
            if index % 2 == parity {
                value *= 2;
                if value > 9 {
                    value -= 9;
                }
            }
            value
        })
        .sum::<u32>()
        % 10
        == 0
}

fn is_email_local(value: u8) -> bool {
    value.is_ascii_alphanumeric() || matches!(value, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn is_email_domain(value: u8) -> bool {
    value.is_ascii_alphanumeric() || matches!(value, b'.' | b'-')
}

fn valid_email_domain(domain: &[u8]) -> bool {
    let Some(dot) = domain.iter().rposition(|value| *value == b'.') else {
        return false;
    };
    dot > 0
        && dot + 2 < domain.len()
        && domain[..dot].iter().any(u8::is_ascii_alphanumeric)
        && domain[dot + 1..].iter().all(u8::is_ascii_alphabetic)
}

fn is_cjk_name_char(value: char) -> bool {
    matches!(value as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF)
}
