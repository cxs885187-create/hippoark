use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::MemoryError;

pub const MAX_SEARCH_QUERY_BYTES: usize = 1024;
const MAX_QUERY_TERMS: usize = 64;

pub(crate) fn normalize_query(query: &str) -> Result<(String, String), MemoryError> {
    if query.is_empty() || query.len() > MAX_SEARCH_QUERY_BYTES {
        return Err(MemoryError::InvalidRequest);
    }
    let normalized = query.nfkc().collect::<String>();
    let normalized = normalized.trim();
    if normalized.is_empty() || normalized.len() > MAX_SEARCH_QUERY_BYTES {
        return Err(MemoryError::InvalidRequest);
    }
    let terms = normalized_terms(normalized);
    if terms.is_empty() || terms.len() > MAX_QUERY_TERMS {
        return Err(MemoryError::InvalidRequest);
    }
    let expression = terms
        .iter()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" OR ");
    Ok((normalized.to_owned(), expression))
}

pub(crate) fn keyword_score(content: &str, query: &str) -> Result<f64, MemoryError> {
    let (normalized_query, _) = normalize_query(query)?;
    let terms = normalized_terms(&normalized_query);
    let content_terms = normalized_terms(content);
    let exact_matches = terms
        .iter()
        .filter(|term| content_terms.iter().any(|content| content == *term))
        .count();
    let occurrences = terms
        .iter()
        .map(|term| {
            content_terms
                .iter()
                .filter(|content| *content == term)
                .count()
        })
        .sum::<usize>();
    Ok(exact_matches as f64 + occurrences as f64 / 1_000.0)
}

fn normalized_terms(value: &str) -> Vec<String> {
    value
        .nfkd()
        .flat_map(char::to_lowercase)
        .filter(|character| !is_combining_mark(*character))
        .collect::<String>()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::keyword_score;

    #[test]
    fn keyword_score_matches_fts_case_and_diacritic_normalization() {
        assert!(keyword_score("CAF\u{00c9} memory marker", "cafe").unwrap() > 0.0);
    }
}
