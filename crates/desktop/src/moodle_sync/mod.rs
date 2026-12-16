pub mod browser;
pub mod client;
pub mod parser;

use std::time::Duration;

use chrono::{DateTime, FixedOffset};
use shared::models::{Subject, Task};

use crate::moodle_sync::browser::authenticate_via_browser;
use crate::moodle_sync::client::{
    MoodleFetchError, MoodleHttpClient, MoodleSession, COURSE_FETCH_DELAY_MS,
    DETAIL_FETCH_DELAY_MS, MAX_ACTIVITY_DETAILS_PER_SYNC,
};
use crate::moodle_sync::parser::{
    apply_activity_detail_to_activity, merge_and_seed_activities, parse_activity_detail_html,
    parse_course_page_html, reconcile_enriched_activities, seed_pending_existing_tasks,
    select_activities_for_detail_fetch, ActivityOrigin, MoodleActivity, SyncItemState,
    SyncedMoodleItem,
};
use crate::storage::{
    clear_moodle_cookies, load_moodle_cookies, save_moodle_base_url, save_moodle_cookies,
    validate_moodle_base_url,
};

#[derive(Debug, Clone)]
pub struct MoodleSyncOptions {
    pub moodle_base_url: String,
    pub scan_courses: bool,
    pub fetch_new_descriptions: bool,
    pub include_old_activities: bool,
    pub ephemeral_profile: bool,
}

#[derive(Debug, Clone)]
pub struct MoodleSyncReport {
    pub normalized_base_url: String,
    pub used_silent_session: bool,
    pub courses_scanned: usize,
    pub timeline_found: usize,
    pub calendar_events_found: usize,
    pub course_activities_found: usize,
    pub details_fetched: usize,
    pub existing_pending_checked: usize,
    pub hidden_old_count: usize,
    pub items: Vec<SyncedMoodleItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SyncMode {
    FullSync,
    VerifyPendingOnly,
}

/// Orquestra a sincronização somente leitura com o Moodle:
/// 1. Tenta reutilizar a sessão salva no cofre do SO (modo silencioso).
/// 2. Se expirada ou ausente, abre janela isolada do Edge/Chrome para Login Microsoft oficial.
/// 3. Coleta Painel (AJAX) + calendário mensal + estado dos cursos + páginas de cursos + tarefas Moodle pendentes do banco.
/// 4. Enriquece prazos, conclusão real e enunciados antes de reconciliar uma única vez no final.
pub async fn sync_moodle(
    options: MoodleSyncOptions,
    reference_local: DateTime<FixedOffset>,
    subjects: Vec<Subject>,
    existing_tasks: Vec<Task>,
) -> Result<MoodleSyncReport, String> {
    run_sync_flow(
        SyncMode::FullSync,
        options,
        reference_local,
        subjects,
        existing_tasks,
    )
    .await
}

/// Revalida rapidamente apenas tarefas do Moodle ainda pendentes já salvas no banco
/// (sem varrer todas as páginas de cursos), buscando prazos ausentes/alterados e status real de conclusão.
pub async fn verify_pending_moodle_tasks(
    options: MoodleSyncOptions,
    reference_local: DateTime<FixedOffset>,
    subjects: Vec<Subject>,
    existing_tasks: Vec<Task>,
) -> Result<MoodleSyncReport, String> {
    run_sync_flow(
        SyncMode::VerifyPendingOnly,
        options,
        reference_local,
        subjects,
        existing_tasks,
    )
    .await
}

async fn run_sync_flow(
    mode: SyncMode,
    options: MoodleSyncOptions,
    reference_local: DateTime<FixedOffset>,
    subjects: Vec<Subject>,
    existing_tasks: Vec<Task>,
) -> Result<MoodleSyncReport, String> {
    let base_url = validate_moodle_base_url(&options.moodle_base_url)?;
    let _ = save_moodle_base_url(&base_url);

    // 1. Tenta modo silencioso primeiro com cookies do cofre do SO.
    let saved_cookie = load_moodle_cookies().ok().flatten();
    let mut used_silent = false;

    let session_result = if let Some(cookie) = saved_cookie {
        let candidate = MoodleSession::new(base_url.clone(), cookie);
        match collect_with_session(
            mode,
            candidate,
            &options,
            reference_local,
            &subjects,
            &existing_tasks,
        )
        .await
        {
            Ok(data) => {
                used_silent = true;
                Ok(data)
            }
            Err(MoodleFetchError::SessionExpired) => {
                let _ = clear_moodle_cookies();
                Err(MoodleFetchError::SessionExpired)
            }
            Err(other) => return Err(other.to_string()),
        }
    } else {
        Err(MoodleFetchError::SessionExpired)
    };

    let collected = match session_result {
        Ok(data) => data,
        Err(MoodleFetchError::SessionExpired) => {
            // 2. Fallback automático: abre navegador local isolado para Login Microsoft.
            let fresh_session =
                authenticate_via_browser(&base_url, options.ephemeral_profile).await?;
            let _ = save_moodle_cookies(fresh_session.cookie_header());
            collect_with_session(
                mode,
                fresh_session,
                &options,
                reference_local,
                &subjects,
                &existing_tasks,
            )
            .await
            .map_err(|err| err.to_string())?
        }
        Err(other) => return Err(other.to_string()),
    };

    Ok(MoodleSyncReport {
        normalized_base_url: collected.normalized_base_url,
        used_silent_session: used_silent,
        courses_scanned: collected.courses_scanned,
        timeline_found: collected.timeline_found,
        calendar_events_found: collected.calendar_events_found,
        course_activities_found: collected.course_activities_found,
        details_fetched: collected.details_fetched,
        existing_pending_checked: collected.existing_pending_checked,
        hidden_old_count: collected.hidden_old_count,
        items: collected.items,
    })
}

struct CollectedData {
    normalized_base_url: String,
    courses_scanned: usize,
    timeline_found: usize,
    calendar_events_found: usize,
    course_activities_found: usize,
    details_fetched: usize,
    existing_pending_checked: usize,
    hidden_old_count: usize,
    items: Vec<SyncedMoodleItem>,
}

async fn collect_with_session(
    mode: SyncMode,
    session: MoodleSession,
    options: &MoodleSyncOptions,
    reference_local: DateTime<FixedOffset>,
    subjects: &[Subject],
    existing_tasks: &[Task],
) -> Result<CollectedData, MoodleFetchError> {
    let mut http = MoodleHttpClient::new(session)?;
    let (sesskey, dashboard_html) = http.fetch_dashboard_and_sesskey().await?;
    let base_url = http.base_url().to_string();
    let now_utc = reference_local.with_timezone(&chrono::Utc);

    if mode == SyncMode::VerifyPendingOnly {
        let calendar_items = http
            .fetch_ajax_calendar_months(&sesskey, reference_local)
            .await?;
        let calendar_events_found = calendar_items.len();

        let mut seeded =
            seed_pending_existing_tasks(existing_tasks, subjects, &base_url, &calendar_items);
        let existing_pending_checked = seeded.len();

        let selected_indices = select_activities_for_detail_fetch(
            &seeded,
            existing_tasks,
            subjects,
            now_utc,
            true,
            MAX_ACTIVITY_DETAILS_PER_SYNC,
        );

        let details_fetched =
            enrich_selected_activities(&http, &mut seeded, &selected_indices, reference_local)
                .await?;

        let reconciled =
            reconcile_enriched_activities(seeded, subjects, existing_tasks, reference_local);

        return Ok(CollectedData {
            normalized_base_url: base_url,
            courses_scanned: 0,
            timeline_found: 0,
            calendar_events_found,
            course_activities_found: 0,
            details_fetched,
            existing_pending_checked,
            hidden_old_count: 0,
            items: reconciled,
        });
    }

    let (timeline_items, courses) = http
        .fetch_ajax_timeline_and_courses(&sesskey, &dashboard_html, reference_local)
        .await?;
    let timeline_found = timeline_items.len();

    let calendar_items = http
        .fetch_ajax_calendar_months(&sesskey, reference_local)
        .await?;
    let calendar_events_found = calendar_items.len();

    let course_ids: Vec<u64> = courses.iter().map(|c| c.id).collect();
    let course_states = http
        .fetch_ajax_courses_completion_state(&sesskey, &course_ids)
        .await?;

    let mut course_activities: Vec<MoodleActivity> = Vec::new();
    let mut courses_scanned = 0usize;

    if options.scan_courses {
        for course in &courses {
            if courses_scanned > 0 {
                tokio::time::sleep(Duration::from_millis(COURSE_FETCH_DELAY_MS)).await;
            }
            match http.get_moodle_html(&course.view_url).await {
                Ok(html) => {
                    courses_scanned += 1;
                    let mut parsed =
                        parse_course_page_html(&html, course, &base_url, reference_local);
                    course_activities.append(&mut parsed);
                }
                Err(MoodleFetchError::SessionExpired) => {
                    return Err(MoodleFetchError::SessionExpired);
                }
                Err(MoodleFetchError::BlockedByWaf(msg)) => {
                    return Err(MoodleFetchError::BlockedByWaf(msg));
                }
                Err(_) => {
                    // Ignora erro isolado de um curso específico para não perder o resto da coleta.
                    continue;
                }
            }
        }
    }

    let course_activities_found = course_activities.len();

    // Pipeline unificado:
    // 1) Mescla Painel + calendário mensal + cursos + estado AJAX + tarefas pendentes do banco.
    let mut merged = merge_and_seed_activities(
        timeline_items,
        calendar_items,
        course_activities,
        &course_states,
        existing_tasks,
        subjects,
        &base_url,
    );

    let existing_pending_checked = merged
        .iter()
        .filter(|act| act.origin == ActivityOrigin::ExistingDb)
        .count();

    // 2) Enriquece páginas de detalhes por prioridade (sem prazo -> pendentes do banco -> novas -> enunciados).
    let details_fetched = if options.fetch_new_descriptions {
        let selected_indices = select_activities_for_detail_fetch(
            &merged,
            existing_tasks,
            subjects,
            now_utc,
            true,
            MAX_ACTIVITY_DETAILS_PER_SYNC,
        );
        enrich_selected_activities(&http, &mut merged, &selected_indices, reference_local).await?
    } else {
        0
    };

    // 3) Reconcilia uma única vez no final com todos os prazos, status de conclusão e enunciados reais.
    let mut reconciled =
        reconcile_enriched_activities(merged, subjects, existing_tasks, reference_local);

    // No sync completo, mantém tarefas semeadas do banco apenas quando houve atualização real detectada.
    reconciled.retain(|item| {
        !(item.origin == ActivityOrigin::ExistingDb
            && matches!(item.state, SyncItemState::Unchanged { .. }))
    });

    let mut hidden_old_count = 0usize;
    if !options.include_old_activities {
        let before = reconciled.len();
        reconciled
            .retain(|item| !(item.is_stale_past && matches!(item.state, SyncItemState::New)));
        hidden_old_count = before.saturating_sub(reconciled.len());
    }

    Ok(CollectedData {
        normalized_base_url: base_url,
        courses_scanned,
        timeline_found,
        calendar_events_found,
        course_activities_found,
        details_fetched,
        existing_pending_checked,
        hidden_old_count,
        items: reconciled,
    })
}

async fn enrich_selected_activities(
    http: &MoodleHttpClient,
    activities: &mut [MoodleActivity],
    selected_indices: &[usize],
    reference_local: DateTime<FixedOffset>,
) -> Result<usize, MoodleFetchError> {
    let mut details_fetched = 0usize;

    for &idx in selected_indices {
        let Some(url) = activities[idx].external_url.clone() else {
            continue;
        };
        if details_fetched > 0 {
            tokio::time::sleep(Duration::from_millis(DETAIL_FETCH_DELAY_MS)).await;
        }
        match http.get_moodle_html(&url).await {
            Ok(html) => {
                details_fetched += 1;
                let detail =
                    parse_activity_detail_html(&html, &activities[idx].module_type, reference_local);
                apply_activity_detail_to_activity(&mut activities[idx], detail);
            }
            Err(MoodleFetchError::SessionExpired) => {
                return Err(MoodleFetchError::SessionExpired);
            }
            Err(MoodleFetchError::BlockedByWaf(msg)) => {
                return Err(MoodleFetchError::BlockedByWaf(msg));
            }
            Err(_) => continue,
        }
    }

    Ok(details_fetched)
}
