use std::env;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, Utc};
use shared::models::{AssessmentKind, DEFAULT_PASSING_GRADE};
use shared::presets::{build_preset_assessments, GradingPreset};
use sqlx::postgres::PgPoolOptions;
use sqlx::Row;
use uuid::Uuid;

fn assessment_kind_str(kind: AssessmentKind) -> &'static str {
    match kind {
        AssessmentKind::Group => "group",
        AssessmentKind::Delivery => "delivery",
        AssessmentKind::Quiz => "quiz",
        AssessmentKind::Exam => "exam",
        AssessmentKind::Project => "project",
        AssessmentKind::Other => "other",
    }
}

fn utc_datetime(year: i32, month: u32, day: u32, hour: u32, min: u32) -> DateTime<Utc> {
    NaiveDate::from_ymd_opt(year, month, day)
        .expect("data válida")
        .and_hms_opt(hour, min, 0)
        .expect("horário válido")
        .and_utc()
}

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();

    let database_url = env::var("DATABASE_URL")
        .expect("DATABASE_URL não definida. Configure o .env na raiz do repositório.");

    let mut target_email: Option<String> = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--email" {
            target_email = args.next().map(|s| s.trim().to_lowercase());
        }
    }

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(60))
        .connect(&database_url)
        .await
        .expect("Falha ao conectar ao PostgreSQL");

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("Falha ao executar migrations");

    let user_id: Uuid = if let Some(email) = target_email {
        let row = sqlx::query("SELECT id FROM users WHERE email = $1")
            .bind(&email)
            .fetch_optional(&pool)
            .await
            .expect("Erro ao consultar usuário")
            .unwrap_or_else(|| panic!("Usuário não encontrado para o e-mail informado"));
        row.try_get("id").expect("id inválido")
    } else {
        let rows = sqlx::query("SELECT id, email FROM users ORDER BY created_at ASC")
            .fetch_all(&pool)
            .await
            .expect("Erro ao listar usuários");
        match rows.len() {
            0 => {
                eprintln!(
                    "Nenhum usuário encontrado no banco. Crie uma conta no app primeiro e rode novamente."
                );
                std::process::exit(1);
            }
            1 => rows[0].try_get("id").expect("id inválido"),
            _ => {
                eprintln!("Mais de um usuário encontrado. Rode passando --email <seu_email>:");
                for row in rows {
                    let mail: String = row.try_get("email").unwrap_or_default();
                    eprintln!("  - {mail}");
                }
                std::process::exit(1);
            }
        }
    };

    let mut tx = pool.begin().await.expect("Erro ao iniciar transação");

    // 1. Garantir semestre ativo 2026/2
    sqlx::query(
        "UPDATE semesters SET is_active = FALSE WHERE user_id = $1 AND is_active = TRUE AND name <> '2026/2'",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .expect("Erro ao desativar outros semestres");

    let existing_sem =
        sqlx::query("SELECT id FROM semesters WHERE user_id = $1 AND name = '2026/2' LIMIT 1")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await
            .expect("Erro ao buscar semestre 2026/2");

    let semester_id: Uuid = if let Some(row) = existing_sem {
        let id: Uuid = row.try_get("id").expect("id inválido");
        sqlx::query("UPDATE semesters SET is_active = TRUE WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .expect("Erro ao ativar semestre 2026/2");
        id
    } else {
        let id = Uuid::new_v4();
        let starts_on = NaiveDate::from_ymd_opt(2026, 8, 1);
        let ends_on = NaiveDate::from_ymd_opt(2026, 12, 20);
        sqlx::query(
            r#"
            INSERT INTO semesters (id, user_id, name, starts_on, ends_on, is_active)
            VALUES ($1, $2, '2026/2', $3, $4, TRUE)
            "#,
        )
        .bind(id)
        .bind(user_id)
        .bind(starts_on)
        .bind(ends_on)
        .execute(&mut *tx)
        .await
        .expect("Erro ao criar semestre 2026/2");
        id
    };

    // 2. Garantir as 6 disciplinas no semestre 2026/2
    let subject_specs = [
        (
            "Análise de Sistemas",
            "1CCOA",
            GradingPreset::TechnicalWithProject,
            "#4B83FF",
        ),
        (
            "Cálculo Computacional e Estatística",
            "1CCOA",
            GradingPreset::TechnicalWithProject,
            "#10B981",
        ),
        (
            "Desenvolvimento SocioEmocional I",
            "1CCOA 2026/1",
            GradingPreset::Custom,
            "#A855F7",
        ),
        (
            "Linguagem de Programação",
            "1CCOA",
            GradingPreset::TechnicalWithProject,
            "#F5B731",
        ),
        (
            "Pesquisa e Inovação I",
            "1CCOA 2026/1",
            GradingPreset::Custom,
            "#EC4899",
        ),
        (
            "Sistemas Operacionais em Nuvem",
            "1CCOA",
            GradingPreset::TechnicalWithProject,
            "#06B6D4",
        ),
    ];

    let mut calc_subject_id = None;
    let mut lp_subject_id = None;
    let mut created_subjects = 0usize;

    for (name, code, preset, color_hex) in subject_specs {
        let existing_sub = sqlx::query(
            "SELECT id FROM subjects WHERE user_id = $1 AND semester_id = $2 AND name = $3 LIMIT 1",
        )
        .bind(user_id)
        .bind(semester_id)
        .bind(name)
        .fetch_optional(&mut *tx)
        .await
        .expect("Erro ao consultar disciplina");

        let subject_id: Uuid = if let Some(row) = existing_sub {
            row.try_get("id").expect("id inválido")
        } else {
            let id = Uuid::new_v4();
            sqlx::query(
                r#"
                INSERT INTO subjects (id, user_id, semester_id, name, code, passing_grade, color_hex)
                VALUES ($1, $2, $3, $4, $5, $6, $7)
                "#,
            )
            .bind(id)
            .bind(user_id)
            .bind(semester_id)
            .bind(name)
            .bind(code)
            .bind(DEFAULT_PASSING_GRADE)
            .bind(color_hex)
            .execute(&mut *tx)
            .await
            .expect("Erro ao inserir disciplina");

            for assessment in build_preset_assessments(id, preset) {
                sqlx::query(
                    r#"
                    INSERT INTO assessments
                        (id, user_id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order)
                    VALUES
                        ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
                    "#,
                )
                .bind(assessment.id)
                .bind(user_id)
                .bind(assessment.subject_id)
                .bind(assessment.parent_id)
                .bind(&assessment.name)
                .bind(assessment_kind_str(assessment.kind))
                .bind(assessment.weight)
                .bind(assessment.max_score)
                .bind(assessment.score)
                .bind(assessment.due_date)
                .bind(&assessment.notes)
                .bind(assessment.sort_order)
                .execute(&mut *tx)
                .await
                .expect("Erro ao inserir avaliação do preset");
            }
            created_subjects += 1;
            id
        };

        if name == "Cálculo Computacional e Estatística" {
            calc_subject_id = Some(subject_id);
        } else if name == "Linguagem de Programação" {
            lp_subject_id = Some(subject_id);
        }
    }

    // 3. Inserir/atualizar as 2 tarefas do Moodle (sem duplicar por título)
    // 10/12/2026 23:59 BRT (-03:00) -> 2026-12-11 02:59:00 UTC
    let tasks = [
        (
            "Entrega imagens",
            calc_subject_id,
            "delivery",
            "done",
            2_i16,
            utc_datetime(2026, 12, 11, 2, 59),
            "Aberto: quinta-feira, 3 dez. 2026, 00:00\n\
             Vencimento: quinta-feira, 10 dez. 2026, 23:59\n\n\
             Coloque no nome da imagem os títulos do prompt:\n\
             - Gere uma imagem de uma nova vila do Club Penguin -> Club_Penguin\n\
             - Gere uma imagem de uma nova vila do Habbo Hotel -> Habbo_Hotel\n\
             - Não gere um elefante rosa de saia -> Elefante\n\
             - Gere uma imagem do final do filme Vingadores Doomsday -> Vingadores\n\
             - Crie uma imagem de uma casa de Lego -> Casa_Lego\n\
             - Gere uma imagem do Geraldo, dono do Amigo Pet -> Amigo_Pet",
        ),
        (
            "Atividade 21 - Desafio Yu-Gi-Oh!",
            lp_subject_id,
            "delivery",
            "todo",
            4_i16,
            utc_datetime(2026, 12, 11, 2, 59),
            "Vencimento: quinta-feira, 10 dez. 2026, 23:59\n\
             Arquivo: exercicio-desafio-yugioh-main.zip (4 dez. 2026, 11:17 AM)\n\n\
             Como entregar:\n\
             1. Faça o download do .zip\n\
             2. Extraia o conteúdo\n\
             3. Leia o README.md, o enunciado estará lá\n\
             4. Zipe a resolução do arquivo e entregue apenas o projeto zipado",
        ),
    ];

    let mut created_tasks = 0usize;
    let mut updated_tasks = 0usize;
    for (title, subject_id, kind, status, effort, due_at, description) in tasks {
        let existing_task =
            sqlx::query("SELECT id FROM tasks WHERE user_id = $1 AND title = $2 LIMIT 1")
                .bind(user_id)
                .bind(title)
                .fetch_optional(&mut *tx)
                .await
                .expect("Erro ao consultar tarefa");

        if let Some(row) = existing_task {
            let task_id: Uuid = row.try_get("id").expect("id inválido");
            if status == "done" {
                sqlx::query(
                    "UPDATE tasks SET description = $1, due_at = $2, status = 'done' WHERE id = $3 AND user_id = $4",
                )
                .bind(description)
                .bind(due_at)
                .bind(task_id)
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .expect("Erro ao atualizar tarefa concluída");
            } else {
                sqlx::query(
                    "UPDATE tasks SET description = $1, due_at = $2 WHERE id = $3 AND user_id = $4",
                )
                .bind(description)
                .bind(due_at)
                .bind(task_id)
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .expect("Erro ao atualizar descrição/prazo da tarefa");
            }
            updated_tasks += 1;
        } else {
            sqlx::query(
                r#"
                INSERT INTO tasks
                    (id, user_id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost)
                VALUES
                    ($1, $2, $3, NULL, $4, $5, $6, $7, $8, $9, 0)
                "#,
            )
            .bind(Uuid::new_v4())
            .bind(user_id)
            .bind(subject_id)
            .bind(title)
            .bind(description)
            .bind(kind)
            .bind(status)
            .bind(due_at)
            .bind(effort)
            .execute(&mut *tx)
            .await
            .expect("Erro ao inserir tarefa");
            created_tasks += 1;
        }
    }

    tx.commit().await.expect("Erro ao confirmar transação");

    println!(
        "Seed Moodle concluído com sucesso! Semestre 2026/2 ativo | Disciplinas criadas: {created_subjects} | Tarefas criadas: {created_tasks} | Tarefas atualizadas: {updated_tasks}"
    );
}
