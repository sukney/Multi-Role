//! 定时任务、默认设置与字典种子。

use anyhow::Result;
use sea_orm::{ConnectionTrait, Statement, Value};

async fn exec(conn: &impl ConnectionTrait, sql: &str, values: Vec<Value>) -> Result<()> {
    conn.execute_raw(Statement::from_sql_and_values(
        conn.get_database_backend(),
        sql.to_string(),
        values,
    ))
    .await?;
    Ok(())
}

pub(super) async fn seed_scheduled_tasks(conn: &impl ConnectionTrait) -> Result<()> {
    use crate::platform::modules::base::scheduler::models::scheduled_task::{
        ActiveModel, Column, Entity,
    };
    use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};

    let now = chrono::Utc::now().naive_utc();
    for job in crate::shared::scheduler::BUILTIN_JOBS {
        if let Some(existing) = Entity::find()
            .filter(Column::Code.eq(job.code))
            .one(conn)
            .await?
        {
            if existing.name != job.name || existing.description != job.description {
                let mut active: ActiveModel = existing.into();
                active.name = Set(job.name.to_string());
                active.description = Set(job.description.to_string());
                active.updated_at = Set(now);
                active.update(conn).await?;
            }
        } else {
            ActiveModel {
                id: Set(crate::shared::idgen::next_id()),
                code: Set(job.code.to_string()),
                name: Set(job.name.to_string()),
                description: Set(job.description.to_string()),
                cron: Set(job.default_cron.to_string()),
                enabled: Set(true),
                last_run_at: Set(None),
                last_status: Set(None),
                created_at: Set(now),
                updated_at: Set(now),
            }
            .insert(conn)
            .await?;
        }
    }
    Ok(())
}

pub(super) async fn seed_settings_and_dictionary(conn: &impl ConnectionTrait) -> Result<()> {
    exec(
        conn,
        "INSERT INTO public.system_settings (scope, category, config) VALUES \
         ('global','site','{\"name\":\"AxBoot\",\"copyright\":\"\"}'::jsonb), \
         ('global','upload','{\"max_size_mb\":64,\"allow_ext\":[\"pdf\",\"png\",\"jpg\",\"xlsx\",\"docx\"]}'::jsonb) \
         ON CONFLICT DO NOTHING",
        Vec::new(),
    )
    .await?;

    let type_id = crate::shared::idgen::next_id();
    exec(
        conn,
        "INSERT INTO public.dictionary_types (id, code, name, description, enabled, sort) \
         VALUES ($1, 'org_nature', '部门性质', '部门性质：总部、门店、部门、仓库', TRUE, 0) \
         ON CONFLICT (code) DO NOTHING",
        vec![type_id.into()],
    )
    .await?;
    let row = conn
        .query_one_raw(Statement::from_string(
            conn.get_database_backend(),
            "SELECT id FROM public.dictionary_types WHERE code = 'org_nature'".to_string(),
        ))
        .await?
        .expect("部门性质字典类型");
    let type_id = row.try_get_by_index::<i64>(0)?;

    for (value, label, tag_type, sort) in [
        ("headquarters", "总部", "primary", 10),
        ("store", "门店", "success", 20),
        ("org", "部门", "warning", 30),
        ("warehouse", "仓库", "info", 40),
    ] {
        exec(
            conn,
            "INSERT INTO public.dictionary_items (id, type_id, value, label, tag_type, sort) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (type_id, value) DO NOTHING",
            vec![
                crate::shared::idgen::next_id().into(),
                type_id.into(),
                value.into(),
                label.into(),
                tag_type.into(),
                sort.into(),
            ],
        )
        .await?;
    }
    Ok(())
}
