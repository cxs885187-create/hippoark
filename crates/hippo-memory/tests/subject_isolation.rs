mod support;

use chrono::Utc;
use hippo_memory::{
    AuthorizationScope, L1AtomInput, L1AtomType, ReviewStatus, SearchPurpose, SearchRequest,
    SearchTask, Sensitivity,
};
use support::{
    SUBJECT_A, SUBJECT_B, TestMemory, approved_turn, open_raw_memory_connection, source_span,
    subject,
};
use uuid::Uuid;

#[allow(clippy::too_many_arguments)]
fn seed_atom(
    memory: &TestMemory,
    subject_id: &str,
    content: &str,
    scope: AuthorizationScope,
    sensitivity: Sensitivity,
    review_status: ReviewStatus,
    expires_at: Option<chrono::DateTime<Utc>>,
) -> hippo_memory::L1AtomRecord {
    let session_id = Uuid::new_v4();
    let turn_id = Uuid::new_v4();
    let segment_id = Uuid::new_v4();
    let approved = approved_turn(subject_id, session_id, turn_id, content);
    memory
        .authority()
        .allow(&approved, segment_id, u32::try_from(content.len()).unwrap());
    let l0 = memory
        .database()
        .capture_l0(&subject(subject_id), &approved, Uuid::new_v4())
        .unwrap();
    let input = L1AtomInput::new(
        L1AtomType::EpisodicEvent,
        content.to_owned(),
        0.9,
        0.8,
        sensitivity,
        scope,
        review_status,
        None,
        Uuid::new_v4(),
        source_span(segment_id, 0, u32::try_from(content.len()).unwrap()),
    );
    let input = match expires_at {
        Some(expiry) => input.with_expiration(expiry),
        None => input,
    };
    memory
        .database()
        .capture_l1(&subject(subject_id), l0.l0_id(), Uuid::new_v4(), input)
        .unwrap()
}

fn seed_approved_atom(memory: &TestMemory, subject_id: &str, content: &str) {
    seed_atom(
        memory,
        subject_id,
        content,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
}

fn local_standard_request(memory: &TestMemory, subject_id: &str, query: &str) -> SearchRequest {
    let request = SearchRequest::new(
        Uuid::new_v4(),
        subject(subject_id),
        query,
        SearchPurpose::LocalAgent,
        SearchTask::LifeReview,
        10,
        Utc::now(),
    )
    .unwrap();
    memory.retrieval_authority().allow(
        &request,
        [AuthorizationScope::LocalAgentUse],
        Sensitivity::Standard,
    );
    request
}

#[test]
fn authorization_review_expiry_and_sensitivity_are_filtered_before_ranking() {
    let memory = TestMemory::new();
    let query = "synthetic eligibility marker";
    seed_atom(
        &memory,
        SUBJECT_A,
        &format!("{query} allowed"),
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    for (scope, sensitivity, status, expires_at) in [
        (
            AuthorizationScope::FamilyAuthorized,
            Sensitivity::Standard,
            ReviewStatus::Approved,
            None,
        ),
        (
            AuthorizationScope::LocalAgentUse,
            Sensitivity::Sensitive,
            ReviewStatus::Approved,
            None,
        ),
        (
            AuthorizationScope::LocalAgentUse,
            Sensitivity::Standard,
            ReviewStatus::PendingReview,
            None,
        ),
        (
            AuthorizationScope::LocalAgentUse,
            Sensitivity::Standard,
            ReviewStatus::Rejected,
            None,
        ),
        (
            AuthorizationScope::LocalAgentUse,
            Sensitivity::Standard,
            ReviewStatus::Approved,
            Some(Utc::now() - chrono::Duration::minutes(1)),
        ),
    ] {
        seed_atom(
            &memory,
            SUBJECT_A,
            &format!("{query} blocked {}", Uuid::new_v4()),
            scope,
            sensitivity,
            status,
            expires_at,
        );
    }

    let response = memory
        .database()
        .search(&local_standard_request(&memory, SUBJECT_A, query))
        .unwrap();
    assert_eq!(response.hits().len(), 1);
    assert!(response.hits()[0].content().ends_with("allowed"));
}

#[test]
fn tombstoned_source_segment_is_excluded_before_fts_and_ranking() {
    let memory = TestMemory::new();
    let content = "synthetic tombstoned retrieval marker";
    let atom = seed_atom(
        &memory,
        SUBJECT_A,
        content,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    let connection = open_raw_memory_connection(memory.path());
    connection
        .execute(
            "INSERT INTO memory_tombstones(
                tombstone_id, subject_id, target_kind, target_id, reason_code,
                request_id, payload_sha256, created_at
             ) VALUES (?1, ?2, 'source_segment', ?3, 'synthetic_retracted', ?4, ?5, ?6)",
            rusqlite::params![
                Uuid::new_v4().to_string(),
                SUBJECT_A,
                atom.source_segment_id().to_string(),
                Uuid::new_v4().to_string(),
                "a".repeat(64),
                Utc::now().to_rfc3339(),
            ],
        )
        .unwrap();
    drop(connection);

    let response = memory
        .database()
        .search(&local_standard_request(&memory, SUBJECT_A, content))
        .unwrap();
    assert!(response.hits().is_empty());
}

#[test]
fn query_and_top_k_boundaries_reject_fts_syntax_and_memory_dos_inputs() {
    let overlong_query = "x".repeat(1025);
    for invalid_query in ["", "   ", "\"*()", overlong_query.as_str()] {
        assert_eq!(
            SearchRequest::new(
                Uuid::new_v4(),
                subject(SUBJECT_A),
                invalid_query,
                SearchPurpose::LocalAgent,
                SearchTask::LifeReview,
                10,
                Utc::now(),
            )
            .unwrap_err(),
            hippo_memory::MemoryError::InvalidRequest
        );
    }
    for invalid_top_k in [0, hippo_memory::MAX_SEARCH_TOP_K + 1] {
        assert_eq!(
            SearchRequest::new(
                Uuid::new_v4(),
                subject(SUBJECT_A),
                "synthetic bounded query",
                SearchPurpose::LocalAgent,
                SearchTask::LifeReview,
                invalid_top_k,
                Utc::now(),
            )
            .unwrap_err(),
            hippo_memory::MemoryError::InvalidRequest
        );
    }

    let memory = TestMemory::new();
    seed_approved_atom(&memory, SUBJECT_A, "synthetic operator query marker");
    let response = memory
        .database()
        .search(&local_standard_request(
            &memory,
            SUBJECT_A,
            "synthetic\" OR * marker",
        ))
        .unwrap();
    assert_eq!(response.hits().len(), 1);
}

#[test]
fn retrieval_never_crosses_subjects_with_identical_text() {
    let memory = TestMemory::new();
    let shared = "synthetic identical weaving memory";
    seed_approved_atom(&memory, SUBJECT_A, shared);
    seed_approved_atom(&memory, SUBJECT_B, shared);

    for query in [
        shared,
        "weaving",
        "\u{ff57}\u{ff45}\u{ff41}\u{ff56}\u{ff49}\u{ff4e}\u{ff47}",
    ] {
        let response = memory
            .database()
            .search(&local_standard_request(&memory, SUBJECT_A, query))
            .unwrap();
        assert!(!response.hits().is_empty());
        assert!(
            response
                .hits()
                .iter()
                .all(|hit| hit.subject_id() == &subject(SUBJECT_A))
        );
    }
}

#[test]
fn hidden_subject_fts_corpus_does_not_change_eligible_keyword_order() {
    let visible_first = "synthetic alpha alpha alpha alpha alpha alpha alpha alpha alpha alpha";
    let visible_second = "synthetic beta";
    let query = "alpha beta";

    let baseline = TestMemory::new();
    let baseline_connection = open_raw_memory_connection(baseline.path());
    support::insert_raw_atom_with_connection(
        &baseline_connection,
        SUBJECT_A,
        visible_first,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    support::insert_raw_atom_with_connection(
        &baseline_connection,
        SUBJECT_A,
        visible_second,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    drop(baseline_connection);
    let baseline_response = baseline
        .database()
        .search(&local_standard_request(&baseline, SUBJECT_A, query))
        .unwrap();
    let baseline_order = baseline_response
        .hits()
        .iter()
        .map(|hit| hit.content().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(baseline_order, vec![visible_first, visible_second]);

    let with_hidden_corpus = TestMemory::new();
    let hidden_connection = open_raw_memory_connection(with_hidden_corpus.path());
    support::insert_raw_atom_with_connection(
        &hidden_connection,
        SUBJECT_A,
        visible_first,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    support::insert_raw_atom_with_connection(
        &hidden_connection,
        SUBJECT_A,
        visible_second,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    for index in 0..128 {
        support::insert_raw_atom_with_connection(
            &hidden_connection,
            SUBJECT_B,
            &format!("synthetic alpha hidden corpus {index:03}"),
            AuthorizationScope::LocalAgentUse,
            Sensitivity::Standard,
            ReviewStatus::Approved,
            None,
        );
    }
    drop(hidden_connection);
    let isolated_response = with_hidden_corpus
        .database()
        .search(&local_standard_request(
            &with_hidden_corpus,
            SUBJECT_A,
            query,
        ))
        .unwrap();
    let isolated_order = isolated_response
        .hits()
        .iter()
        .map(|hit| hit.content().to_owned())
        .collect::<Vec<_>>();

    assert_eq!(isolated_order, baseline_order);
}
