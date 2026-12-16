use std::collections::HashSet;

use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDate, NaiveTime, TimeZone, Utc};
use uuid::Uuid;

use crate::models::{Subject, Task, TaskKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportDuplicateStatus {
    New,
    Duplicate { existing_task_id: Uuid },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedMoodleTask {
    pub title: String,
    pub description: Option<String>,
    pub kind: TaskKind,
    pub due_at: Option<DateTime<Utc>>,
    pub effort: u8,
    pub raw_course: Option<String>,
    pub matched_subject_id: Option<Uuid>,
    pub duplicate_status: ImportDuplicateStatus,
}

/// Normaliza texto em português para comparações tolerantes a acentos, caixa e pontuação.
pub fn normalize_for_match(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;

    for ch in input.chars().flat_map(char::to_lowercase) {
        let mapped = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };

        if mapped == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }

    out.trim().to_string()
}

/// Faz o parsing de texto copiado do Moodle (Linha do tempo, Próximos eventos ou página de atividade),
/// associando automaticamente disciplinas e marcando tarefas já cadastradas.
pub fn parse_moodle_text(
    raw_text: &str,
    reference_local: DateTime<FixedOffset>,
    subjects: &[Subject],
    existing_tasks: &[Task],
) -> Vec<ParsedMoodleTask> {
    let lines: Vec<String> = raw_text
        .lines()
        .map(|l| l.trim().to_string())
        .collect();

    if lines.iter().all(|l| l.is_empty()) {
        return Vec::new();
    }

    let raw_items = if looks_like_single_activity_page(&lines) {
        parse_single_activity_page(&lines, reference_local, subjects)
    } else {
        let parsed = parse_timeline_or_upcoming(&lines, reference_local);
        if parsed.is_empty() && !looks_like_only_url(&lines) {
            parse_single_activity_page(&lines, reference_local, subjects)
        } else {
            parsed
        }
    };

    let mut seen_in_batch: HashSet<String> = HashSet::new();
    let mut results = Vec::new();

    for item in raw_items {
        let title = collapse_spaces(&clean_moodle_title(&item.title));
        if title.is_empty() || is_ui_noise_line(&title) {
            continue;
        }

        let title_norm = normalize_for_match(&title);
        if title_norm.is_empty() {
            continue;
        }

        let matched_subject_id = item
            .raw_course
            .as_deref()
            .and_then(|c| match_subject(c, subjects))
            .or_else(|| match_subject(&title, subjects));

        let batch_key = format!(
            "{title_norm}|{}",
            matched_subject_id
                .map(|id| id.to_string())
                .unwrap_or_default()
        );
        if !seen_in_batch.insert(batch_key) {
            continue;
        }

        let kind = infer_task_kind(&title, item.raw_kind_hint.as_deref());
        let effort = default_effort_for_kind(kind);
        let duplicate_status = detect_duplicate(&title_norm, matched_subject_id, existing_tasks);

        results.push(ParsedMoodleTask {
            title,
            description: item
                .description
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            kind,
            due_at: item.due_at,
            effort,
            raw_course: item.raw_course,
            matched_subject_id,
            duplicate_status,
        });
    }

    results
}

#[derive(Debug)]
struct RawParsedItem {
    title: String,
    description: Option<String>,
    due_at: Option<DateTime<Utc>>,
    raw_course: Option<String>,
    raw_kind_hint: Option<String>,
}

/// Indica se o texto colado contém apenas uma URL (ex.: link direto do Moodle).
pub fn is_only_url_paste(raw_text: &str) -> bool {
    let lines: Vec<String> = raw_text
        .lines()
        .map(|l| l.trim().to_string())
        .collect();
    looks_like_only_url(&lines)
}

fn looks_like_only_url(lines: &[String]) -> bool {
    let non_empty: Vec<&str> = lines
        .iter()
        .map(String::as_str)
        .filter(|l| !l.is_empty())
        .collect();
    non_empty.len() == 1
        && (non_empty[0].starts_with("http://") || non_empty[0].starts_with("https://"))
}

fn collapse_spaces(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn looks_like_single_activity_page(lines: &[String]) -> bool {
    let mut due_markers = 0usize;
    let mut has_assign_status_marker = false;

    for l in lines {
        let norm = normalize_for_match(l);
        if norm.starts_with("vencimento ")
            || norm.starts_with("data de entrega ")
            || norm.starts_with("fecha ")
            || norm == "data de entrega"
            || norm == "vencimento"
        {
            due_markers += 1;
        }
        if norm == "status de envio"
            || norm.starts_with("status de envio ")
            || norm == "status da avaliacao"
            || norm.starts_with("status da avaliacao ")
            || norm == "envios de arquivo"
            || norm == "comentarios sobre o envio"
            || norm == "remover envio"
            || norm == "tempo restante"
            || norm.starts_with("tempo restante ")
        {
            has_assign_status_marker = true;
        }
    }

    due_markers == 1 || has_assign_status_marker
}

fn looks_like_course_header_line(line: &str, subjects: &[Subject]) -> bool {
    if line.len() > 110 {
        return false;
    }
    let norm = normalize_for_match(line);
    // Padrões comuns do cabeçalho de curso na SPTech: "1CCOA - Cálculo Computacional e Estatística 2026/2"
    if (norm.starts_with("1ccoa ") || norm.starts_with("2ccoa ") || norm.starts_with("3ccoa "))
        && (line.contains(" - ") || line.contains("202"))
    {
        return true;
    }
    match_subject(line, subjects).is_some()
        && (line.contains("202") || line.contains(" - ") || norm.split_whitespace().count() <= 8)
}

fn looks_like_section_breadcrumb_line(line: &str) -> bool {
    let norm = normalize_for_match(line);
    (norm.starts_with("aula ")
        || norm.starts_with("semana ")
        || norm.starts_with("modulo ")
        || norm.starts_with("topico ")
        || norm.starts_with("unidade "))
        && line.len() <= 70
}

fn is_assign_footer_marker(line: &str) -> bool {
    let norm = normalize_for_match(line);
    norm == "status de envio"
        || norm.starts_with("status de envio ")
        || norm == "status da avaliacao"
        || norm.starts_with("status da avaliacao ")
        || norm == "ultima modificacao"
        || norm.starts_with("ultima modificacao ")
        || norm == "envios de arquivo"
        || norm == "comentarios sobre o envio"
        || norm == "remover envio"
        || norm == "editar envio"
        || norm == "adicionar envio"
}

fn parse_single_activity_page(
    lines: &[String],
    reference_local: DateTime<FixedOffset>,
    subjects: &[Subject],
) -> Vec<RawParsedItem> {
    // Se o usuário copiou a página inteira (Ctrl+A), ancora no cabeçalho do curso
    // (ex.: "1CCOA - Cálculo Computacional e Estatística 2026/2") — sempre ANTES de
    // "Aberto:"/"Vencimento:" e sem confundir com linhas explícitas "Curso: ..." — para
    // descartar todo o menu superior ("SPTech", "Serviços Digitais", "E-mail", "Portal TOTVS", etc.).
    let before_dates_limit = lines
        .iter()
        .position(|l| {
            let n = normalize_for_match(l);
            n.starts_with("aberto ")
                || n.starts_with("vencimento ")
                || n.starts_with("data de entrega ")
        })
        .unwrap_or(lines.len())
        .min(40);
    let start_idx = (0..before_dates_limit)
        .find(|&idx| {
            let l = &lines[idx];
            !l.is_empty()
                && strip_label_prefix(l, &["curso:", "disciplina:"]).is_none()
                && looks_like_course_header_line(l, subjects)
        })
        .unwrap_or(0);

    let mut title = String::new();
    let mut due_at = None;
    let mut raw_course = None;
    let mut desc_lines: Vec<String> = Vec::new();
    let mut passed_due_or_open = false;
    let mut in_footer_table = false;
    let mut expect_due_on_next_line = false;

    for line in &lines[start_idx..] {
        if line.is_empty() {
            if !in_footer_table && !desc_lines.is_empty() {
                desc_lines.push(String::new());
            }
            continue;
        }

        if expect_due_on_next_line {
            expect_due_on_next_line = false;
            if let Some(dt) = parse_datetime_inline(line, reference_local) {
                due_at = Some(dt);
                continue;
            }
        }

        let norm = normalize_for_match(line);

        // Captura prazo tanto no formato "Vencimento: ..." quanto em tabela "Data de entrega\t..." ou em duas linhas
        if let Some(rest) = strip_label_prefix(
            line,
            &["vencimento:", "data de entrega:", "fecha:", "data de entrega\t", "vencimento\t"],
        ) {
            if let Some(dt) = parse_datetime_inline(rest, reference_local) {
                due_at = Some(dt);
            }
            passed_due_or_open = true;
            if !in_footer_table {
                desc_lines.push(line.clone());
            }
            continue;
        }
        if norm == "data de entrega" || norm == "vencimento" {
            expect_due_on_next_line = true;
            passed_due_or_open = true;
            continue;
        }

        if is_assign_footer_marker(line) {
            in_footer_table = true;
            continue;
        }

        if in_footer_table {
            // Dentro da tabela de envio no rodapé, só procuramos eventual "Data de entrega" (já tratada acima)
            // e ignoramos status/anexos/comentários para não poluir a descrição.
            continue;
        }

        if is_ui_noise_line(line) {
            continue;
        }

        if let Some(rest) = strip_label_prefix(line, &["aberto:", "abertura:"]) {
            let _ = rest;
            passed_due_or_open = true;
            desc_lines.push(line.clone());
            continue;
        }

        if let Some(rest) = strip_label_prefix(line, &["curso:", "disciplina:"]) {
            if !rest.is_empty() {
                raw_course = Some(rest.to_string());
            }
            continue;
        }

        if title.is_empty() && !passed_due_or_open {
            if raw_course.is_none() && looks_like_course_header_line(line, subjects) {
                raw_course = Some(line.clone());
                continue;
            }
            if looks_like_section_breadcrumb_line(line) {
                continue;
            }
            if is_counter_badge_line(line) {
                continue;
            }
            if !norm.starts_with("arquivo ") {
                title = collapse_spaces(line);
                continue;
            }
        }

        // Evita duplicar o título repetido (breadcrumb + <h1>) ou rótulos de conclusão logo abaixo do título
        if !title.is_empty()
            && desc_lines.is_empty()
            && (normalize_for_match(line) == normalize_for_match(&title)
                || is_activity_header_chrome(line))
        {
            continue;
        }

        desc_lines.push(line.clone());
    }

    if title.is_empty() {
        return Vec::new();
    }

    let description = format_description_lines(&desc_lines);

    vec![RawParsedItem {
        title,
        description,
        due_at,
        raw_course,
        raw_kind_hint: None,
    }]
}

fn is_counter_badge_line(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && trimmed.len() <= 3 && trimmed.chars().all(|c| c.is_ascii_digit())
}

fn is_activity_header_chrome(line: &str) -> bool {
    let norm = normalize_for_match(line);
    matches!(
        norm.as_str(),
        "condicoes de conclusao"
            | "marcar como feito"
            | "feito"
            | "pendente"
            | "pendente receber nota"
            | "receber nota"
            | "fazer um envio"
            | "visualizar"
            | "concluido"
    ) || norm.starts_with("feito ")
        || norm.starts_with("pendente ")
}

/// Remove ou converte caracteres que o motor de fontes desktop renderiza como quadrados (`□`),
/// preservando acentuação PT-BR e legibilidade.
pub fn sanitize_display_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\u{00A0}' => out.push(' '),
            '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' | '\r' => {}
            '•' | '·' => out.push('-'),
            '—' | '–' => out.push('-'),
            '→' => out.push_str("->"),
            '“' | '”' => out.push('"'),
            '‘' | '’' => out.push('\''),
            '…' => out.push_str("..."),
            '\t' => out.push('\t'),
            c if c.is_control() && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

fn starts_with_numbered_item(s: &str) -> bool {
    let trimmed = s.trim_start();
    let mut chars = trimmed.chars().peekable();
    let mut digits = 0;
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            digits += 1;
            chars.next();
        } else {
            break;
        }
    }
    if digits == 0 || digits > 2 {
        return false;
    }
    matches!(chars.next(), Some('.') | Some(')')) && matches!(chars.next(), Some(' '))
}

fn split_tab_grid_line(line: &str) -> Vec<String> {
    if !line.contains('\t') {
        return vec![line.to_string()];
    }

    let parts: Vec<&str> = line
        .split('\t')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() <= 1 {
        return parts.into_iter().map(str::to_string).collect();
    }

    // Se o lado direito de uma divisão por TAB começar com item numerado (ex: "O que aconteceu?\t2. Diagnóstica"),
    // separa em linhas individuais para que cartões lado a lado virem uma lista vertical legível.
    if parts.iter().skip(1).any(|p| starts_with_numbered_item(p)) {
        return parts.into_iter().map(str::to_string).collect();
    }

    // Caso contrário, trata como linha tabular de 2+ colunas ("| col1 | col2 | col3 |") sem TAB.
    vec![format!("| {} |", parts.join(" | "))]
}

fn looks_like_section_heading(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.len() > 75 {
        return false;
    }
    if trimmed.starts_with('|')
        || trimmed.starts_with("- ")
        || starts_with_numbered_item(trimmed)
    {
        return false;
    }
    if trimmed.ends_with(':') {
        return true;
    }
    let words = trimmed.split_whitespace().count();
    let ends_sentence = trimmed.ends_with('.') || trimmed.ends_with('?') || trimmed.ends_with('!');
    words <= 9 && !ends_sentence && trimmed.chars().next().is_some_and(char::is_uppercase)
}

fn format_description_lines(raw_lines: &[String]) -> Option<String> {
    let mut expanded: Vec<String> = Vec::new();
    for raw in raw_lines {
        let cleaned = sanitize_display_text(raw);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            expanded.push(String::new());
            continue;
        }
        if is_activity_header_chrome(trimmed) {
            continue;
        }
        for piece in split_tab_grid_line(trimmed) {
            let clean_piece = piece.replace('\t', "  ");
            expanded.push(clean_piece.trim().to_string());
        }
    }

    let mut formatted: Vec<String> = Vec::new();
    let mut prev_was_table = false;

    for line in expanded {
        if line.is_empty() {
            if !formatted.is_empty() && formatted.last().is_some_and(|l| !l.is_empty()) {
                formatted.push(String::new());
            }
            prev_was_table = false;
            continue;
        }

        let is_table = line.starts_with('|') && line.ends_with('|');

        // Espaço antes de iniciar uma tabela ou logo após terminar uma tabela
        if is_table && !prev_was_table {
            if !formatted.is_empty() && formatted.last().is_some_and(|l| !l.is_empty()) {
                formatted.push(String::new());
            }
        } else if !is_table && prev_was_table {
            if formatted.last().is_some_and(|l| !l.is_empty()) {
                formatted.push(String::new());
            }
        } else if !is_table && looks_like_section_heading(&line) {
            // Respiro visual antes de subtítulos/seções (ex.: "A base de dados", "Entregáveis finais e regras")
            if !formatted.is_empty() && formatted.last().is_some_and(|l| !l.is_empty()) {
                let prev_is_heading = formatted
                    .last()
                    .is_some_and(|prev| looks_like_section_heading(prev));
                if !prev_is_heading {
                    formatted.push(String::new());
                }
            }
        }

        formatted.push(line);
        prev_was_table = is_table;
    }

    while formatted.last().is_some_and(|l| l.is_empty()) {
        formatted.pop();
    }

    if formatted.is_empty() {
        None
    } else {
        Some(formatted.join("\n"))
    }
}

fn parse_timeline_or_upcoming(
    lines: &[String],
    reference_local: DateTime<FixedOffset>,
) -> Vec<RawParsedItem> {
    let mut items: Vec<RawParsedItem> = Vec::new();
    let mut current_day: Option<NaiveDate> = None;
    let mut i = 0;

    while i < lines.len() {
        let line = &lines[i];
        if line.is_empty() || is_ui_noise_line(line) {
            i += 1;
            continue;
        }

        // Caso 1: Cabeçalho de dia na Linha do tempo (sem horário na mesma linha)
        if parse_datetime_inline(line, reference_local).is_none() {
            if let Some(day) = parse_date_only(line, reference_local) {
                current_day = Some(day);
                i += 1;
                continue;
            }
        }

        // Caso 2: Linha de horário isolado (Linha do tempo: "23:59" -> título -> curso/subtítulo)
        if let Some(time) = parse_time_only(line) {
            let day = current_day.unwrap_or_else(|| reference_local.date_naive());
            let due_at = local_to_utc(day, time, reference_local.offset());
            i += 1;

            // Pula linhas vazias ou ruído até o título
            while i < lines.len() && (lines[i].is_empty() || is_ui_noise_line(&lines[i])) {
                i += 1;
            }
            if i >= lines.len() {
                break;
            }

            let title = lines[i].clone();
            i += 1;

            let mut raw_course = None;
            let mut raw_kind_hint = None;
            let mut desc_parts: Vec<String> = Vec::new();

            // Coleta metadados imediatamente seguintes (curso, tipo, descrição) até próximo dia/hora/evento
            while i < lines.len() {
                let next = &lines[i];
                if next.is_empty() {
                    i += 1;
                    // Linha em branco pode separar eventos; se o próximo item parecer novo evento, para.
                    if looks_like_next_event_start(lines, i, reference_local) {
                        break;
                    }
                    continue;
                }
                if is_ui_noise_line(next) {
                    i += 1;
                    break;
                }
                if parse_time_only(next).is_some()
                    || parse_date_only(next, reference_local).is_some()
                    || parse_datetime_inline(next, reference_local).is_some()
                {
                    break;
                }

                if let Some((hint, course)) = split_moodle_subtitle(next) {
                    if raw_kind_hint.is_none() {
                        raw_kind_hint = hint;
                    }
                    if raw_course.is_none() {
                        raw_course = course;
                    }
                    i += 1;
                    continue;
                }

                if let Some(course) = strip_label_prefix(next, &["curso:", "disciplina:"]) {
                    raw_course = Some(course.to_string());
                    i += 1;
                    continue;
                }

                if let Some(kind_hint) = strip_label_prefix(next, &["tipo de evento:"]) {
                    raw_kind_hint = Some(kind_hint.to_string());
                    i += 1;
                    continue;
                }

                if let Some(desc) = strip_label_prefix(next, &["descrição:", "descricao:"]) {
                    if !desc.is_empty() {
                        desc_parts.push(desc.to_string());
                    }
                    i += 1;
                    continue;
                }

                // Se ainda não temos curso e a próxima linha parece ser o nome do curso, captura como curso
                if raw_course.is_none() {
                    raw_course = Some(next.clone());
                    i += 1;
                    break;
                }

                break;
            }

            items.push(RawParsedItem {
                title,
                description: if desc_parts.is_empty() {
                    None
                } else {
                    Some(desc_parts.join("\n"))
                },
                due_at: Some(due_at),
                raw_course,
                raw_kind_hint,
            });
            continue;
        }

        // Caso 3: Próximos eventos (Título na linha atual e data+hora na próxima linha não-vazia)
        if let Some(next_idx) = next_non_empty_index(lines, i + 1) {
            if let Some(due_at) = parse_datetime_inline(&lines[next_idx], reference_local) {
                let title = line.clone();
                i = next_idx + 1;

                let mut raw_course = None;
                let mut raw_kind_hint = None;
                let mut desc_parts: Vec<String> = Vec::new();

                while i < lines.len() {
                    let cur = &lines[i];
                    if cur.is_empty() {
                        i += 1;
                        if looks_like_next_event_start(lines, i, reference_local) {
                            break;
                        }
                        continue;
                    }
                    if is_ui_noise_line(cur) {
                        i += 1;
                        continue;
                    }
                    if parse_time_only(cur).is_some()
                        || parse_date_only(cur, reference_local).is_some()
                        || parse_datetime_inline(cur, reference_local).is_some()
                    {
                        break;
                    }
                    // Se esta linha for o título do próximo evento (próxima linha tem data+hora), para
                    if let Some(after) = next_non_empty_index(lines, i + 1) {
                        if parse_datetime_inline(&lines[after], reference_local).is_some() {
                            break;
                        }
                    }

                    if let Some(course) = strip_label_prefix(cur, &["curso:", "disciplina:"]) {
                        if !course.is_empty() {
                            raw_course = Some(course.to_string());
                        }
                        i += 1;
                        continue;
                    }
                    if let Some(kind_hint) = strip_label_prefix(cur, &["tipo de evento:"]) {
                        if !kind_hint.is_empty() {
                            raw_kind_hint = Some(kind_hint.to_string());
                        }
                        i += 1;
                        continue;
                    }
                    if let Some(desc) = strip_label_prefix(cur, &["descrição:", "descricao:"]) {
                        if !desc.is_empty() {
                            desc_parts.push(desc.to_string());
                        }
                        i += 1;
                        continue;
                    }
                    if let Some((hint, course)) = split_moodle_subtitle(cur) {
                        if raw_kind_hint.is_none() {
                            raw_kind_hint = hint;
                        }
                        if raw_course.is_none() {
                            raw_course = course;
                        }
                        i += 1;
                        continue;
                    }

                    if raw_course.is_none() && desc_parts.is_empty() && cur.len() <= 90 {
                        raw_course = Some(cur.clone());
                    } else {
                        desc_parts.push(cur.clone());
                    }
                    i += 1;
                }

                items.push(RawParsedItem {
                    title,
                    description: if desc_parts.is_empty() {
                        None
                    } else {
                        Some(desc_parts.join("\n"))
                    },
                    due_at: Some(due_at),
                    raw_course,
                    raw_kind_hint,
                });
                continue;
            }
        }

        // Caso 4: Linha com data+hora seguida pelo título (ex: "10 dez. 2026, 23:59" -> título)
        if let Some(due_at) = parse_datetime_inline(line, reference_local) {
            if let Some(next_idx) = next_non_empty_index(lines, i + 1) {
                let candidate = &lines[next_idx];
                if !is_ui_noise_line(candidate)
                    && parse_datetime_inline(candidate, reference_local).is_none()
                    && parse_date_only(candidate, reference_local).is_none()
                {
                    let title = candidate.clone();
                    i = next_idx + 1;

                    let mut raw_course = None;
                    let mut raw_kind_hint = None;
                    if let Some(sub_idx) = next_non_empty_index(lines, i) {
                        let sub = &lines[sub_idx];
                        if !is_ui_noise_line(sub)
                            && parse_datetime_inline(sub, reference_local).is_none()
                            && parse_date_only(sub, reference_local).is_none()
                            && parse_time_only(sub).is_none()
                        {
                            if let Some((hint, course)) = split_moodle_subtitle(sub) {
                                raw_kind_hint = hint;
                                raw_course = course;
                                i = sub_idx + 1;
                            } else if let Some(course) =
                                strip_label_prefix(sub, &["curso:", "disciplina:"])
                            {
                                raw_course = Some(course.to_string());
                                i = sub_idx + 1;
                            } else if sub.len() <= 80 {
                                raw_course = Some(sub.clone());
                                i = sub_idx + 1;
                            }
                        }
                    }

                    items.push(RawParsedItem {
                        title,
                        description: None,
                        due_at: Some(due_at),
                        raw_course,
                        raw_kind_hint,
                    });
                    continue;
                }
            }
        }

        i += 1;
    }

    items
}

fn next_non_empty_index(lines: &[String], start: usize) -> Option<usize> {
    (start..lines.len()).find(|&idx| !lines[idx].is_empty())
}

fn looks_like_next_event_start(
    lines: &[String],
    start: usize,
    reference_local: DateTime<FixedOffset>,
) -> bool {
    let Some(idx) = next_non_empty_index(lines, start) else {
        return true;
    };
    let line = &lines[idx];
    if parse_time_only(line).is_some()
        || parse_date_only(line, reference_local).is_some()
        || parse_datetime_inline(line, reference_local).is_some()
    {
        return true;
    }
    if let Some(after) = next_non_empty_index(lines, idx + 1) {
        if parse_datetime_inline(&lines[after], reference_local).is_some() {
            return true;
        }
    }
    false
}

fn strip_label_prefix<'a>(line: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    let lower = line.to_lowercase();
    for prefix in prefixes {
        if lower.starts_with(prefix) {
            return Some(line[prefix.len()..].trim());
        }
    }
    None
}

fn split_moodle_subtitle(line: &str) -> Option<(Option<String>, Option<String>)> {
    for sep in [" · ", " • ", " | "] {
        if let Some((left, right)) = line.split_once(sep) {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty() && !r.is_empty() {
                return Some((Some(l.to_string()), Some(r.to_string())));
            }
        }
    }
    None
}

pub fn clean_moodle_title(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for suffix in [
        " está marcada para esta data",
        " esta marcada para esta data",
        " está vencendo",
        " esta vencendo",
        " é devido",
        " e devido",
        " fecha",
        " is due",
    ] {
        let lower = s.to_lowercase();
        if lower.ends_with(suffix) {
            let new_len = s.len().saturating_sub(suffix.len());
            s.truncate(new_len);
            s = s.trim().to_string();
        }
    }
    s
}

fn is_ui_noise_line(line: &str) -> bool {
    let norm = normalize_for_match(line);
    if norm.is_empty() {
        return true;
    }
    matches!(
        norm.as_str(),
        "adicionar envio"
            | "editar envio"
            | "visualizar atividade"
            | "ir para a atividade"
            | "responder questionario"
            | "tentar responder o questionario agora"
            | "mostrar mais atividades"
            | "mostrar mais"
            | "linha do tempo"
            | "proximos eventos"
            | "calendario"
            | "ordenar por datas"
            | "ordenar por cursos"
            | "todos"
            | "atrasado"
            | "atrasados"
            | "proximos 7 dias"
            | "proximos 30 dias"
            | "proximos 3 meses"
            | "proximos 6 meses"
            | "pagina inicial"
            | "painel"
            | "meus cursos"
            | "sptech"
            | "servicos digitais"
            | "e mail"
            | "email"
            | "portal totvs"
            | "ir para o conteudo principal"
            | "alternar menu"
            | "notificacoes"
            | "mensagens"
            | "abrir indice do curso"
            | "fechar indice do curso"
            | "curso"
            | "notas"
            | "participantes"
            | "competencias"
            | "emblemas"
            | "buscar por nome ou tipo de atividade"
            | "ir para o calendario"
            | "nova atividade"
            | "exportar calendario"
            | "importar calendario"
    )
}

fn parse_time_only(line: &str) -> Option<NaiveTime> {
    let trimmed = line.trim();
    if trimmed.len() > 11 {
        return None;
    }
    extract_time_token(trimmed).and_then(|(t, consumed_all)| consumed_all.then_some(t))
}

fn extract_time_token(s: &str) -> Option<(NaiveTime, bool)> {
    let trimmed = s
        .trim()
        .trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ')'));
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_lowercase();
    let (core, is_pm, is_am) = if let Some(c) = lower.strip_suffix(" pm") {
        (c.trim(), true, false)
    } else if let Some(c) = lower.strip_suffix(" am") {
        (c.trim(), false, true)
    } else if let Some(c) = lower.strip_suffix("pm") {
        (c.trim(), true, false)
    } else if let Some(c) = lower.strip_suffix("am") {
        (c.trim(), false, true)
    } else {
        (lower.as_str(), false, false)
    };

    let (h_str, m_str) = core.split_once(':').or_else(|| core.split_once('h'))?;
    if !(1..=2).contains(&h_str.len())
        || m_str.len() != 2
        || !h_str.bytes().all(|b| b.is_ascii_digit())
        || !m_str.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut hour: u32 = h_str.parse().ok()?;
    let minute: u32 = m_str.parse().ok()?;
    if minute > 59 {
        return None;
    }

    if is_pm {
        // O Moodle PT-BR às vezes exibe formato 24h com sufixo "PM" (ex.: "23:54 PM").
        if hour == 0 || hour > 23 {
            return None;
        }
        if hour < 12 {
            hour += 12;
        }
    } else if is_am {
        if hour == 0 || hour > 23 {
            return None;
        }
        if hour == 12 {
            hour = 0;
        }
    } else if hour > 23 {
        return None;
    }

    let time = NaiveTime::from_hms_opt(hour, minute, 0)?;
    Some((time, true))
}

fn parse_date_only(line: &str, reference_local: DateTime<FixedOffset>) -> Option<NaiveDate> {
    let norm = normalize_for_match(line);
    if norm == "hoje" || norm == "today" {
        return Some(reference_local.date_naive());
    }
    if norm == "amanha" || norm == "tomorrow" {
        return Some(reference_local.date_naive() + Duration::days(1));
    }
    if norm == "ontem" || norm == "yesterday" {
        return Some(reference_local.date_naive() - Duration::days(1));
    }

    // Formato numérico: DD/MM/YYYY, DD/MM/YY, DD.MM.YYYY, DD-MM-YYYY ou YYYY-MM-DD
    // (também aceita prefixo opcional de dia da semana, ex.: "qui, 17/12/2026")
    let trimmed = line.trim();
    if let Some(d) = parse_numeric_date(trimmed) {
        return Some(d);
    }
    if let Some(d) = parse_weekday_prefixed_numeric_date(trimmed) {
        return Some(d);
    }

    // Formato extenso PT-BR / EN: "qui, 17 dez. 2026", "10 de dez. de 2026", "December 17, 2026", "10 dezembro"
    parse_pt_words_date(&norm, reference_local.date_naive())
}

pub fn parse_datetime_inline(
    line: &str,
    reference_local: DateTime<FixedOffset>,
) -> Option<DateTime<Utc>> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Encontra o último token que seja um horário válido (ex: "23:59", "23h59", "11:17 PM")
    let (date_part, time) = split_trailing_time(trimmed)?;
    let date_clean = strip_trailing_time_connectors(date_part);

    if date_clean.is_empty() {
        return None;
    }

    let day = parse_date_only(date_clean, reference_local)?;
    Some(local_to_utc(day, time, reference_local.offset()))
}

/// Extrai data e hora de um fragmento textual já identificado como prazo/fechamento
/// (ex.: frases de `.quizinfo`, linhas de `.activity-dates`, ou datas com sufixos como `(atrasado)` ou `.`).
pub fn extract_datetime_from_fragment(
    text: &str,
    reference_local: DateTime<FixedOffset>,
) -> Option<DateTime<Utc>> {
    let cleaned = collapse_spaces(&sanitize_display_text(text));
    if cleaned.is_empty() {
        return None;
    }

    // Caminho rápido: o fragmento inteiro já é um datetime inline válido
    if let Some(dt) = parse_datetime_inline(&cleaned, reference_local) {
        return Some(dt);
    }

    let tokens: Vec<&str> = cleaned
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();

    let mut i = 0;
    while i < tokens.len() {
        // Verifica primeiro formato de 2 tokens ("11:59" + "PM" / "PM.")
        let mut found_time: Option<(NaiveTime, usize)> = None;
        if i + 1 < tokens.len() {
            let next_clean = tokens[i + 1]
                .trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ')'))
                .to_lowercase();
            if next_clean == "am" || next_clean == "pm" {
                let combined = format!("{} {}", tokens[i], tokens[i + 1]);
                if let Some((time, _)) = extract_time_token(&combined) {
                    found_time = Some((time, i + 2));
                }
            }
        }
        if found_time.is_none() {
            if let Some((time, _)) = extract_time_token(tokens[i]) {
                found_time = Some((time, i + 1));
            }
        }

        if let Some((time, next_i)) = found_time {
            // Remove conectores imediatamente antes do horário ("às", "as", "at", "-", "|")
            let mut end = i;
            while end > 0 && is_time_connector_token(tokens[end - 1]) {
                end -= 1;
            }

            // Testa janelas imediatamente anteriores (da maior para a menor, priorizando ano explícito)
            let max_window = end.min(7);
            for win_len in (1..=max_window).rev() {
                let start = end - win_len;
                let candidate = tokens[start..end].join(" ");
                let trimmed_cand = candidate
                    .trim_start_matches('(')
                    .trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | '-' | '|' | ')'))
                    .trim();

                if let Some(day) = parse_date_only(trimmed_cand, reference_local) {
                    return Some(local_to_utc(day, time, reference_local.offset()));
                }

                // Suporta rótulo colado à data sem espaço (ex.: "Vencimento:17/12/2026")
                if let Some((before_colon, after_colon)) = trimmed_cand.split_once(':') {
                    if !before_colon.is_empty()
                        && before_colon.chars().any(char::is_alphabetic)
                        && !after_colon.trim().is_empty()
                    {
                        if let Some(day) = parse_date_only(after_colon.trim(), reference_local) {
                            return Some(local_to_utc(day, time, reference_local.offset()));
                        }
                    }
                }
            }

            i = next_i;
            continue;
        }

        i += 1;
    }

    None
}

fn is_time_connector_token(token: &str) -> bool {
    let trimmed = token.trim_matches(|c: char| matches!(c, ',' | '-' | '|' | ';'));
    if trimmed.is_empty() {
        return true;
    }
    let norm = normalize_for_match(trimmed);
    matches!(norm.as_str(), "as" | "at")
}

fn strip_trailing_time_connectors(s: &str) -> &str {
    let mut cur = s.trim();
    loop {
        let trimmed = cur.trim_end_matches(|c: char| matches!(c, ',' | '-' | '|' | ' '));
        let mut stripped = None;
        if let Some((before, last)) = trimmed.rsplit_once(char::is_whitespace) {
            let norm_last = normalize_for_match(last);
            if matches!(norm_last.as_str(), "as" | "at") {
                stripped = Some(before.trim_end());
            }
        }
        if let Some(next) = stripped {
            cur = next;
            continue;
        }
        return trimmed;
    }
}

fn split_trailing_time(s: &str) -> Option<(&str, NaiveTime)> {
    // Tenta separar os últimos 2 tokens (para "11:17 PM" / "11:59 PM.") ou último token ("23:59" / "23h59.")
    let trimmed = s.trim();
    if let Some((before, last)) = trimmed.rsplit_once(|c: char| c.is_whitespace() || c == ',') {
        let lower_last = last
            .trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ')'))
            .to_lowercase();
        if lower_last == "am" || lower_last == "pm" {
            if let Some((before2, hhmm)) =
                before.trim_end().rsplit_once(|c: char| c.is_whitespace() || c == ',')
            {
                let combined = format!("{hhmm} {last}");
                if let Some((time, _)) = extract_time_token(&combined) {
                    return Some((before2, time));
                }
            }
        }
        if let Some((time, _)) = extract_time_token(last) {
            return Some((before, time));
        }
    }
    None
}

fn expand_two_digit_year(two_digit: i32) -> i32 {
    if two_digit >= 70 {
        1900 + two_digit
    } else {
        2000 + two_digit
    }
}

fn parse_year_token(token: &str) -> Option<i32> {
    if !token.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match token.len() {
        4 => {
            let year: i32 = token.parse().ok()?;
            (1900..=2199).contains(&year).then_some(year)
        }
        2 => {
            let year: i32 = token.parse().ok()?;
            Some(expand_two_digit_year(year))
        }
        _ => None,
    }
}

fn is_weekday_token(token: &str) -> bool {
    matches!(
        token,
        "segunda"
            | "terca"
            | "quarta"
            | "quinta"
            | "sexta"
            | "sabado"
            | "domingo"
            | "feira"
            | "seg"
            | "ter"
            | "qua"
            | "qui"
            | "sex"
            | "sab"
            | "dom"
            | "monday"
            | "tuesday"
            | "wednesday"
            | "thursday"
            | "friday"
            | "saturday"
            | "sunday"
            | "mon"
            | "tue"
            | "tues"
            | "wed"
            | "thu"
            | "thur"
            | "thurs"
            | "fri"
            | "sat"
            | "sun"
    )
}

fn parse_weekday_prefixed_numeric_date(s: &str) -> Option<NaiveDate> {
    let parts: Vec<&str> = s
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let last = *parts.last()?;
    let day = parse_numeric_date(last)?;
    let prefix_norm = normalize_for_match(&parts[..parts.len() - 1].join(" "));
    if prefix_norm.is_empty() {
        return None;
    }
    if prefix_norm.split_whitespace().all(is_weekday_token) {
        Some(day)
    } else {
        None
    }
}

fn parse_numeric_date(s: &str) -> Option<NaiveDate> {
    let trimmed = s.trim();
    let sep = if trimmed.contains('/') {
        '/'
    } else if trimmed.contains('.') {
        '.'
    } else if trimmed.contains('-') {
        '-'
    } else {
        return None;
    };

    let mut parts = trimmed.split(sep);
    let p0 = parts.next()?;
    let p1 = parts.next()?;
    let p2 = parts.next()?;
    if parts.next().is_some() {
        return None;
    }

    if ![p0, p1, p2]
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }

    // ISO: YYYY-MM-DD
    if sep == '-' && p0.len() == 4 && (1..=2).contains(&p1.len()) && (1..=2).contains(&p2.len()) {
        let year = parse_year_token(p0)?;
        let month: u32 = p1.parse().ok()?;
        let day: u32 = p2.parse().ok()?;
        return NaiveDate::from_ymd_opt(year, month, day);
    }

    // DD/MM/YYYY, DD/MM/YY, DD.MM.YYYY, DD.MM.YY, DD-MM-YYYY, DD-MM-YY
    if (1..=2).contains(&p0.len()) && (1..=2).contains(&p1.len()) {
        let day: u32 = p0.parse().ok()?;
        let month: u32 = p1.parse().ok()?;
        let year = parse_year_token(p2)?;
        return NaiveDate::from_ymd_opt(year, month, day);
    }

    None
}

fn parse_pt_words_date(norm: &str, reference_date: NaiveDate) -> Option<NaiveDate> {
    let tokens: Vec<&str> = norm
        .split_whitespace()
        .filter(|t| *t != "de" && !is_weekday_token(t))
        .collect();

    if tokens.len() < 2 || tokens.len() > 3 {
        return None;
    }

    // Suporta tanto "17 dez 2026" (PT-BR / EN-GB) quanto "december 17 2026" (EN-US)
    let (day, month) = if let (Ok(d), Some(m)) =
        (tokens[0].parse::<u32>(), parse_month_name(tokens[1]))
    {
        (d, m)
    } else if let (Some(m), Ok(d)) = (parse_month_name(tokens[0]), tokens[1].parse::<u32>()) {
        (d, m)
    } else {
        return None;
    };

    let year: i32 = if tokens.len() == 3 {
        parse_year_token(tokens[2])?
    } else {
        infer_year(reference_date, month, day)
    };

    NaiveDate::from_ymd_opt(year, month, day)
}

fn infer_year(reference_date: NaiveDate, month: u32, day: u32) -> i32 {
    let cur_year = reference_date.year();
    let candidate = NaiveDate::from_ymd_opt(cur_year, month, day);
    if let Some(c) = candidate {
        let diff_days = (c - reference_date).num_days();
        if diff_days < -180 {
            return cur_year + 1;
        }
        if diff_days > 180 {
            return cur_year - 1;
        }
    }
    cur_year
}

fn parse_month_name(token: &str) -> Option<u32> {
    match token {
        "jan" | "janeiro" | "january" => Some(1),
        "fev" | "fevereiro" | "feb" | "february" => Some(2),
        "mar" | "marco" | "march" => Some(3),
        "abr" | "abril" | "apr" | "april" => Some(4),
        "mai" | "maio" | "may" => Some(5),
        "jun" | "junho" | "june" => Some(6),
        "jul" | "julho" | "july" => Some(7),
        "ago" | "agosto" | "aug" | "august" => Some(8),
        "set" | "setembro" | "sep" | "sept" | "september" => Some(9),
        "out" | "outubro" | "oct" | "october" => Some(10),
        "nov" | "novembro" | "november" => Some(11),
        "dez" | "dezembro" | "dec" | "december" => Some(12),
        _ => None,
    }
}

fn local_to_utc(day: NaiveDate, time: NaiveTime, offset: &FixedOffset) -> DateTime<Utc> {
    let naive = day.and_time(time);
    offset
        .from_local_datetime(&naive)
        .single()
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&naive))
}

/// Faz o casamento aproximado do nome de curso vindo do Moodle com a lista de disciplinas do usuário.
pub fn match_subject(raw_course: &str, subjects: &[Subject]) -> Option<Uuid> {
    let course_norm = normalize_for_match(raw_course);
    if course_norm.len() < 3 {
        return None;
    }

    // 1. Match exato normalizado
    for subject in subjects {
        if normalize_for_match(&subject.name) == course_norm {
            return Some(subject.id);
        }
    }

    // 2. Contenção direta (ex: "1CCOA - Linguagem de Programação" contém "Linguagem de Programação")
    for subject in subjects {
        let subj_norm = normalize_for_match(&subject.name);
        if subj_norm.len() >= 5 && (course_norm.contains(&subj_norm) || subj_norm.contains(&course_norm)) {
            return Some(subject.id);
        }
    }

    // 3. Sobreposição de tokens relevantes (ignora stopwords e códigos de turma comuns)
    let course_tokens: HashSet<&str> = course_norm
        .split_whitespace()
        .filter(|t| is_significant_subject_token(t))
        .collect();
    if course_tokens.is_empty() {
        return None;
    }

    let mut best: Option<(Uuid, usize)> = None;
    for subject in subjects {
        let subj_norm = normalize_for_match(&subject.name);
        let subj_tokens: Vec<&str> = subj_norm
            .split_whitespace()
            .filter(|t| is_significant_subject_token(t))
            .collect();
        let overlap = subj_tokens
            .iter()
            .filter(|t| course_tokens.contains(*t))
            .count();

        let qualifies = overlap >= 2
            || (overlap == 1 && subj_tokens.iter().any(|t| t.len() >= 7 && course_tokens.contains(t)));
        if qualifies && best.is_none_or(|(_, best_score)| overlap > best_score) {
            best = Some((subject.id, overlap));
        }
    }

    best.map(|(id, _)| id)
}

fn is_significant_subject_token(token: &str) -> bool {
    if token.len() < 3 {
        return false;
    }
    if token.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    !matches!(
        token,
        "das" | "dos" | "para" | "com" | "sem" | "por" | "curso" | "turma" | "disciplina" | "1ccoa" | "2ccoa"
    )
}

pub fn infer_task_kind(title: &str, hint: Option<&str>) -> TaskKind {
    let combined = format!(
        "{} {}",
        normalize_for_match(title),
        hint.map(normalize_for_match).unwrap_or_default()
    );

    if combined.contains("prova")
        || combined.contains("questionario")
        || combined.contains("quiz")
        || combined.contains("integrada")
        || combined.contains("simulado")
        || combined.contains("exame")
        || combined.contains("avaliacao")
    {
        TaskKind::Exam
    } else if combined.contains("projeto") || combined.contains("sprint") {
        TaskKind::Project
    } else if combined.contains("leitura") || combined.contains("revisao") || combined.contains("estudo") {
        TaskKind::Study
    } else {
        TaskKind::Delivery
    }
}

pub fn default_effort_for_kind(kind: TaskKind) -> u8 {
    match kind {
        TaskKind::Exam => 4,
        TaskKind::Project => 4,
        TaskKind::Delivery => 3,
        TaskKind::Study => 2,
        TaskKind::Other => 2,
    }
}

fn detect_duplicate(
    title_norm: &str,
    matched_subject_id: Option<Uuid>,
    existing_tasks: &[Task],
) -> ImportDuplicateStatus {
    for task in existing_tasks {
        if normalize_for_match(&task.title) != title_norm {
            continue;
        }
        let subject_compatible = match (matched_subject_id, task.subject_id) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };
        if subject_compatible {
            return ImportDuplicateStatus::Duplicate {
                existing_task_id: task.id,
            };
        }
    }
    ImportDuplicateStatus::New
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, TimeZone, Utc};
    use uuid::Uuid;

    use super::*;
    use crate::models::TaskStatus;

    fn brt_ref(year: i32, month: u32, day: u32) -> DateTime<FixedOffset> {
        let brt = FixedOffset::west_opt(3 * 3600).unwrap();
        brt.with_ymd_and_hms(year, month, day, 12, 0, 0).unwrap()
    }

    fn sample_subjects() -> Vec<Subject> {
        let sem = Uuid::new_v4();
        vec![
            Subject {
                id: Uuid::new_v4(),
                semester_id: sem,
                name: "Linguagem de Programação".to_string(),
                code: Some("1CCOA".to_string()),
                passing_grade: 6.0,
                color_hex: None,
            },
            Subject {
                id: Uuid::new_v4(),
                semester_id: sem,
                name: "Cálculo Computacional e Estatística".to_string(),
                code: Some("1CCOA".to_string()),
                passing_grade: 6.0,
                color_hex: None,
            },
            Subject {
                id: Uuid::new_v4(),
                semester_id: sem,
                name: "Análise de Sistemas".to_string(),
                code: Some("1CCOA".to_string()),
                passing_grade: 6.0,
                color_hex: None,
            },
        ]
    }

    #[test]
    fn parses_moodle_timeline_with_multiple_days_and_ignores_ui_noise() {
        let subjects = sample_subjects();
        let text = "\
Linha do tempo
Ordenar por datas

quinta-feira, 10 dezembro 2026
23:59
Atividade 21 - Desafio Yu-Gi-Oh!
Entrega da tarefa · 1CCOA - Linguagem de Programação
Adicionar envio

sexta-feira, 11 dezembro 2026
19:00
Questionário Integrada AC3
Questionário fecha · Cálculo Computacional e Estatística
Responder questionário
Mostrar mais atividades
";

        let parsed = parse_moodle_text(text, brt_ref(2026, 12, 9), &subjects, &[]);
        assert_eq!(parsed.len(), 2);

        assert_eq!(parsed[0].title, "Atividade 21 - Desafio Yu-Gi-Oh!");
        assert_eq!(parsed[0].kind, TaskKind::Delivery);
        assert_eq!(parsed[0].matched_subject_id, Some(subjects[0].id));
        // 10/12/2026 23:59 BRT (-03:00) == 11/12/2026 02:59 UTC
        assert_eq!(
            parsed[0].due_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 11, 2, 59, 0).unwrap())
        );

        assert_eq!(parsed[1].title, "Questionário Integrada AC3");
        assert_eq!(parsed[1].kind, TaskKind::Exam);
        assert_eq!(parsed[1].matched_subject_id, Some(subjects[1].id));
        assert_eq!(
            parsed[1].due_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 11, 22, 0, 0).unwrap())
        );
    }

    #[test]
    fn parses_upcoming_events_with_relative_dates_and_strips_moodle_suffix() {
        let subjects = sample_subjects();
        let text = "\
Próximos eventos

Entrega Sprint 3 está marcada para esta data
Hoje, 23:59
Tipo de evento: Evento de curso
Curso: 1CCOA - Análise de Sistemas

Lista de Estatística
Amanhã, 18:30
Curso: Calculo Computacional e Estatistica
";

        let parsed = parse_moodle_text(text, brt_ref(2026, 12, 10), &subjects, &[]);
        assert_eq!(parsed.len(), 2);

        assert_eq!(parsed[0].title, "Entrega Sprint 3");
        assert_eq!(parsed[0].kind, TaskKind::Project);
        assert_eq!(parsed[0].matched_subject_id, Some(subjects[2].id));
        assert_eq!(
            parsed[0].due_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 11, 2, 59, 0).unwrap())
        );

        assert_eq!(parsed[1].title, "Lista de Estatística");
        assert_eq!(parsed[1].matched_subject_id, Some(subjects[1].id));
        assert_eq!(
            parsed[1].due_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 11, 21, 30, 0).unwrap())
        );
    }

    #[test]
    fn parses_single_activity_page_preserving_description() {
        let subjects = sample_subjects();
        let text = "\
Entrega imagens
Aberto: quinta-feira, 3 dez. 2026, 00:00
Vencimento: quinta-feira, 10 dez. 2026, 23:59
Curso: Cálculo Computacional e Estatística

Coloque no nome da imagem os títulos do prompt:
- Gere uma imagem de uma casa de Lego -> Casa_Lego
";

        let parsed = parse_moodle_text(text, brt_ref(2026, 12, 9), &subjects, &[]);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Entrega imagens");
        assert_eq!(parsed[0].matched_subject_id, Some(subjects[1].id));
        assert_eq!(
            parsed[0].due_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 11, 2, 59, 0).unwrap())
        );
        let desc = parsed[0].description.as_deref().unwrap_or("");
        assert!(desc.contains("Casa_Lego"));
    }

    #[test]
    fn detects_duplicates_against_existing_tasks_and_within_same_paste() {
        let subjects = sample_subjects();
        let existing_id = Uuid::new_v4();
        let existing = vec![Task {
            id: existing_id,
            subject_id: Some(subjects[0].id),
            assessment_id: None,
            title: "Atividade 21 - Desafio Yu-Gi-Oh!".to_string(),
            description: None,
            kind: TaskKind::Delivery,
            status: TaskStatus::Todo,
            due_at: None,
            effort: 4,
            manual_boost: 0,
            external_source: None,
            external_id: None,
            external_url: None,
        }];

        let text = "\
Atividade 21 - Desafio Yu-Gi-Oh!
10/12/2026 23:59
Curso: Linguagem de Programação

Atividade 21 - Desafio Yu-Gi-Oh!
10/12/2026 23:59
Curso: Linguagem de Programação

Nova Entrega AC3
15/12/2026 23:59
Curso: Análise de Sistemas
";

        let parsed = parse_moodle_text(text, brt_ref(2026, 12, 9), &subjects, &existing);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0].duplicate_status,
            ImportDuplicateStatus::Duplicate {
                existing_task_id: existing_id
            }
        );
        assert_eq!(parsed[1].duplicate_status, ImportDuplicateStatus::New);
    }

    #[test]
    fn parses_assignment_page_without_due_date_and_cleans_footer() {
        let subjects = sample_subjects();
        let text = "\
1CCOA - Cálculo Computacional e Estatística 2026/2
Aula 12 - 08/12/2026
Mini Desafio - Fluxo de Dados  (e-commerce)
Mini Desafio - Fluxo de Dados  (e-commerce)

Mini Desafio: As 4 Etapas de Análise de Dados
Analise um conjunto público de pedidos respondendo às quatro etapas em sequência.
O que entregar:
Notebook ou projeto (Python ou R) com o código organizado por etapa e comentado.

Editar envio
Remover envio
Status de envio
Status de envio
Enviado para avaliação
Status da avaliação
Não avaliado
Última modificação
terça-feira, 8 dez. 2026, 23:54
Envios de arquivo
entrega.zip
8 dezembro 2026, 23:54 PM
Comentários sobre o envio
Comentários (0)
";

        let parsed = parse_moodle_text(text, brt_ref(2026, 12, 12), &subjects, &[]);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Mini Desafio - Fluxo de Dados (e-commerce)");
        assert_eq!(parsed[0].matched_subject_id, Some(subjects[1].id));
        assert_eq!(parsed[0].due_at, None);
        assert_eq!(parsed[0].kind, TaskKind::Delivery);

        let desc = parsed[0].description.as_deref().unwrap_or("");
        assert!(desc.contains("As 4 Etapas de Análise de Dados"));
        assert!(desc.contains("Notebook ou projeto"));
        assert!(!desc.contains("Status de envio"));
        assert!(!desc.contains("Última modificação"));
    }

    #[test]
    fn rejects_url_only_paste_and_parses_table_due_date_in_two_lines() {
        let subjects = sample_subjects();
        assert!(is_only_url_paste(
            "https://moodle.exemplo.edu/mod/assign/view.php?id=12345"
        ));
        assert!(parse_moodle_text(
            "https://moodle.exemplo.edu/mod/assign/view.php?id=12345",
            brt_ref(2026, 12, 12),
            &subjects,
            &[],
        )
        .is_empty());

        let text = "\
1CCOA - Linguagem de Programação 2026/2
Aula 14 - 12/12/2026
Atividade Prática - Coleções
Atividade Prática - Coleções
Resolva os exercícios propostos no enunciado.
Status de envio
Data de entrega
sexta-feira, 18 dez. 2026, 23:59
";
        let parsed = parse_moodle_text(text, brt_ref(2026, 12, 12), &subjects, &[]);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Atividade Prática - Coleções");
        assert_eq!(parsed[0].matched_subject_id, Some(subjects[0].id));
        assert_eq!(
            parsed[0].due_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 19, 2, 59, 0).unwrap())
        );
    }

    #[test]
    fn parses_ctrl_a_assignment_page_without_menu_noise_or_tabs() {
        let subjects = sample_subjects();
        let text = "\
SPTech
Serviços Digitais
E-mail
Portal TOTVS
4
1CCOA - Cálculo Computacional e Estatística 2026/2
Aula 12 - 08/12/2026
Mini Desafio - Fluxo de Dados  (e-commerce)
Mini Desafio - Fluxo de Dados  (e-commerce)
Condições de conclusão
Mini Desafio: As 4 Etapas de Análise de Dados
Execute uma análise ponta a ponta sobre dados de pedidos.
1. Descritiva
O que aconteceu?\t2. Diagnóstica
Por que aconteceu?\t3. Preditiva
O que vai acontecer?\t4. Prescritiva
O que devemos fazer?
A base de dados
Dataset público dividido em tabelas CSV.
Arquivo\tO que tem\tChave para juntar
orders_dataset\tStatus do pedido e datas\torder_id, customer_id
order_items_dataset\tItens de cada pedido\torder_id, product_id, seller_id
Atenção a dois cuidados:
Use customer_unique_id para contar clientes únicos.
Entregáveis finais e regras
O que entregar:
Notebook ou projeto (Python ou R).
Editar envio
Remover envio
Status de envio
Enviado para avaliação
";

        let parsed = parse_moodle_text(text, brt_ref(2026, 12, 12), &subjects, &[]);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Mini Desafio - Fluxo de Dados (e-commerce)");
        assert_eq!(parsed[0].matched_subject_id, Some(subjects[1].id));

        let desc = parsed[0].description.as_deref().unwrap_or("");
        assert!(!desc.contains('\t'), "descrição não pode conter TABs");
        assert!(!desc.contains("Serviços Digitais"));
        assert!(!desc.contains("Portal TOTVS"));
        assert!(!desc.contains("Condições de conclusão"));
        assert!(!desc.contains("Status de envio"));
        assert!(desc.starts_with("Mini Desafio: As 4 Etapas de Análise de Dados"));
        assert!(desc.lines().any(|l| l == "2. Diagnóstica"));
        assert!(desc.lines().any(|l| l == "3. Preditiva"));
        assert!(desc.lines().any(|l| l == "4. Prescritiva"));
        assert!(desc.contains("| Arquivo | O que tem | Chave para juntar |"));
        assert!(desc.contains("| orders_dataset | Status do pedido e datas | order_id, customer_id |"));
    }

    #[test]
    fn parses_abbreviated_weekdays_en_us_and_two_digit_years() {
        let reference = brt_ref(2026, 12, 15);
        // 17/12/2026 23:59 BRT (-03:00) == 18/12/2026 02:59 UTC
        let expected_dec17 = Some(Utc.with_ymd_and_hms(2026, 12, 18, 2, 59, 0).unwrap());

        assert_eq!(
            parse_datetime_inline("qui, 17 dez. 2026, 23:59", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("Thu, 17 Dec 2026, 23:59", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("December 17, 2026, 11:59 PM", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("Thu, Dec 17, 2026, 11:59 PM.", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("December 17, 26 at 11:59 PM", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("qui, 17 dez 26, 23:59", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("December 17, 23:59", reference),
            expected_dec17
        );

        // Todos os dias abreviados PT-BR e EN
        for weekday in [
            "seg", "ter", "qua", "qui", "sex", "sáb.", "dom", "mon", "tue", "wed", "thu", "fri",
            "sat", "sun",
        ] {
            let line = format!("{weekday}, 17 dez. 2026, 23:59");
            assert_eq!(
                parse_datetime_inline(&line, reference),
                expected_dec17,
                "falhou para dia abreviado: {line}"
            );
        }
    }

    #[test]
    fn parses_numeric_date_variants_and_time_formats() {
        let reference = brt_ref(2026, 12, 15);
        let expected_dec17 = Some(Utc.with_ymd_and_hms(2026, 12, 18, 2, 59, 0).unwrap());

        assert_eq!(
            parse_datetime_inline("17/12/26 às 23h59", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("17.12.2026 23:59", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("17-12-2026, 23:59", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("qui, 17/12/2026, 23:59", reference),
            expected_dec17
        );
        assert_eq!(
            parse_datetime_inline("2026-12-17 23:59", reference),
            expected_dec17
        );

        // Pontuação final em tokens de horário e formato 23h59
        let expected_2359 = NaiveTime::from_hms_opt(23, 59, 0).unwrap();
        for token in [
            "23:59.",
            "23:59,",
            "23:59;",
            "23:59)",
            "23h59",
            "23h59.",
            "11:59 PM.",
            "11:59 PM)",
        ] {
            assert_eq!(
                extract_time_token(token).map(|(t, _)| t),
                Some(expected_2359),
                "falhou para token de horário: {token}"
            );
        }

        // Rejeita formatos inválidos / durações
        for invalid in ["24h", "23h", "24:00", "23:60", "23h5", "abc:de", ""] {
            assert_eq!(
                extract_time_token(invalid),
                None,
                "não deveria aceitar token inválido: {invalid}"
            );
        }

        // Garante que ano de 2 dígitos vira 2026 (nunca ano 0026)
        assert_eq!(
            parse_numeric_date("17/12/26"),
            NaiveDate::from_ymd_opt(2026, 12, 17)
        );
        assert_eq!(
            parse_numeric_date("17.12.2026"),
            NaiveDate::from_ymd_opt(2026, 12, 17)
        );
        assert_eq!(
            parse_numeric_date("17-12-2026"),
            NaiveDate::from_ymd_opt(2026, 12, 17)
        );
        assert_eq!(parse_numeric_date("17/12/123"), None);
    }

    #[test]
    fn extracts_datetime_from_prose_and_suffixed_fragments() {
        let reference = brt_ref(2026, 12, 15);
        let expected_dec17 = Some(Utc.with_ymd_and_hms(2026, 12, 18, 2, 59, 0).unwrap());
        let expected_dec18 = Some(Utc.with_ymd_and_hms(2026, 12, 19, 2, 59, 0).unwrap());

        assert_eq!(
            extract_datetime_from_fragment(
                "Este questionário será fechado em sexta-feira, 18 dez. 2026, 23:59.",
                reference
            ),
            expected_dec18
        );
        assert_eq!(
            extract_datetime_from_fragment("qui, 17 dez. 2026, 23:59 (atrasado)", reference),
            expected_dec17
        );
        assert_eq!(
            extract_datetime_from_fragment(
                "Vencimento: 17/12/26 às 23h59 (atrasado).",
                reference
            ),
            expected_dec17
        );
        assert_eq!(
            extract_datetime_from_fragment(
                "This quiz will close on December 17, 2026, 11:59 PM.",
                reference
            ),
            expected_dec17
        );
        assert_eq!(
            extract_datetime_from_fragment("Prazo:17.12.2026 23:59", reference),
            expected_dec17
        );
        assert_eq!(
            extract_datetime_from_fragment("Disponível até amanhã às 18h30.", reference),
            Some(Utc.with_ymd_and_hms(2026, 12, 16, 21, 30, 0).unwrap())
        );

        // Fragmentos sem data+hora válidas devem retornar None com segurança
        for non_date in [
            "",
            "Sem prazo definido.",
            "Tempo limite: 01:30",
            "Pontuação: 10/10",
            "23:59",
            "Aula 12 - 08/12/2026",
        ] {
            assert_eq!(
                extract_datetime_from_fragment(non_date, reference),
                None,
                "não deveria extrair data de: {non_date}"
            );
        }
    }
}
