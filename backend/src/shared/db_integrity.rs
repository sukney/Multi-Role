//! 数据库完整性与历史脏数据清理。
//!
//! 所有语句都必须由调用方在表结构同步事务内执行，避免清理和外键创建只完成一半。

use sea_orm::{ConnectionTrait, DbBackend, Statement, Value};
use std::fmt::Write as _;

fn quote_identifier(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn qualified(schema: &str, table: &str) -> String {
    format!("{}.{}", quote_identifier(schema), quote_identifier(table))
}

fn columns(values: &[&str]) -> String {
    values
        .iter()
        .map(|value| quote_identifier(value))
        .collect::<Vec<_>>()
        .join(", ")
}

async fn execute(conn: &impl ConnectionTrait, sql: String) -> Result<u64, sea_orm::DbErr> {
    conn.execute_raw(Statement::from_string(DbBackend::Postgres, sql))
        .await
        .map(|result| result.rows_affected())
}

async fn execute_and_warn(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    action: &str,
    sql: String,
) -> Result<(), sea_orm::DbErr> {
    let affected = execute(conn, sql).await?;
    if affected > 0 {
        tracing::warn!(
            schema,
            table,
            action,
            affected,
            "database integrity cleanup applied"
        );
    }
    Ok(())
}

async fn relation_exists(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    name: &str,
) -> Result<bool, sea_orm::DbErr> {
    let row = conn
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT 1 FROM pg_constraint  \
             WHERE conname = $1 AND conrelid = $2::regclass",
            vec![Value::from(name), Value::from(qualified(schema, table))],
        ))
        .await?;
    Ok(row.is_some())
}

async fn ensure_unique_index(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    name: &str,
    index_columns: &[&str],
    predicate: Option<&str>,
) -> Result<(), sea_orm::DbErr> {
    let mut sql = format!(
        "CREATE UNIQUE INDEX IF NOT EXISTS {} ON {} ({})",
        quote_identifier(name),
        qualified(schema, table),
        columns(index_columns)
    );
    if let Some(predicate) = predicate {
        write!(sql, " WHERE {predicate}").expect("writing to String cannot fail");
    }
    execute(conn, sql).await.map(|_| ())
}

#[allow(clippy::too_many_arguments)]
async fn ensure_foreign_key(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    name: &str,
    local_columns: &[&str],
    reference_schema: &str,
    reference_table: &str,
    reference_columns: &[&str],
    on_delete: &str,
) -> Result<(), sea_orm::DbErr> {
    if relation_exists(conn, schema, table, name).await? {
        return Ok(());
    }
    let sql = format!(
        "ALTER TABLE {} ADD CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {} ({}) ON DELETE {on_delete}",
        qualified(schema, table),
        quote_identifier(name),
        columns(local_columns),
        qualified(reference_schema, reference_table),
        columns(reference_columns)
    );
    execute(conn, sql).await.map(|_| ())
}

async fn table_exists(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
) -> Result<bool, sea_orm::DbErr> {
    Ok(conn
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT 1 FROM information_schema.tables WHERE table_schema = $1 AND table_name = $2",
            vec![Value::from(schema), Value::from(table)],
        ))
        .await?
        .is_some())
}

async fn column_exists(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    column: &str,
) -> Result<bool, sea_orm::DbErr> {
    Ok(conn
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT 1 FROM information_schema.columns  \
             WHERE table_schema = $1 AND table_name = $2 AND column_name = $3",
            vec![Value::from(schema), Value::from(table), Value::from(column)],
        ))
        .await?
        .is_some())
}

async fn clear_duplicate_optional_credentials<C: ConnectionTrait>(
    conn: &C,
    schema: &str,
    table: &str,
) -> Result<(), sea_orm::DbErr> {
    for column in ["email", "phone"] {
        if !column_exists(conn, schema, table, column).await? {
            continue;
        }
        let sql = format!(
            "UPDATE {table_name} p SET {column} = NULL  \
             WHERE p.{column} IS NOT NULL AND EXISTS ( \
                 SELECT 1 FROM {table_name} q  \
                 WHERE q.{column} = p.{column} \
                       AND (q.created_at, q.id) < (p.created_at, p.id) \
             )",
            table_name = qualified(schema, table),
            column = quote_identifier(column),
        );
        execute_and_warn(
            conn,
            schema,
            table,
            &format!("clear duplicate {column}"),
            sql,
        )
        .await?;
    }
    Ok(())
}

async fn merge_duplicate_roles<C: ConnectionTrait>(
    conn: &C,
    schema: &str,
) -> Result<(), sea_orm::DbErr> {
    let roles = qualified(schema, "roles");
    let duplicate_cte = format!(
        "WITH RECURSIVE ranked AS ( \
             SELECT id, \
                    first_value(id) OVER (PARTITION BY code ORDER BY created_at, id) AS survivor_id \
             FROM {roles} \
         ), dup AS ( \
             SELECT id, survivor_id FROM ranked \
             WHERE id <> survivor_id \
         )"
    );

    for (relation, parent_column, columns) in [
        ("user_roles", "role_id", "user_id"),
        ("role_menus", "role_id", "menu_id"),
        ("role_orgs", "role_id", "org_id"),
    ] {
        let relation_name = qualified(schema, relation);
        let sql = format!(
            "{duplicate_cte} \
             INSERT INTO {relation_name} ({quote_parent}, {quote_other}) \
             SELECT DISTINCT d.survivor_id, r.{quote_other} \
             FROM {relation_name} r JOIN dup d ON r.{quote_parent} = d.id \
             ON CONFLICT DO NOTHING",
            quote_parent = quote_identifier(parent_column),
            quote_other = quote_identifier(columns),
        );
        execute_and_warn(
            conn,
            schema,
            relation,
            "merge duplicate role relations",
            sql,
        )
        .await?;

        let sql = format!(
            "{duplicate_cte} \
             DELETE FROM {relation_name} r USING dup d \
             WHERE r.{quote_parent} = d.id",
            quote_parent = quote_identifier(parent_column),
        );
        execute(conn, sql).await?;
    }

    let sql = format!(
        "{duplicate_cte} \
         DELETE FROM {roles} r USING dup d WHERE r.id = d.id"
    );
    execute_and_warn(conn, schema, "roles", "merge duplicate role codes", sql).await?;
    Ok(())
}

async fn merge_duplicate_orgs<C: ConnectionTrait>(
    conn: &C,
    schema: &str,
    user_table: &str,
    include_role_orgs: bool,
) -> Result<(), sea_orm::DbErr> {
    let orgs = qualified(schema, "orgs");
    let users = qualified(schema, user_table);
    let role_orgs = qualified(schema, "role_orgs");
    let duplicate_cte = format!(
        "WITH RECURSIVE ranked AS ( \
             SELECT id, \
                    first_value(id) OVER (PARTITION BY code ORDER BY created_at, id) AS survivor_id \
             FROM {orgs} \
         ), dup AS ( \
             SELECT id, survivor_id FROM ranked \
             WHERE id <> survivor_id \
         )"
    );

    // 保留节点若位于被合并节点的后代链上，先把父节点断开，避免合并后形成环。
    let sql = format!(
        "{duplicate_cte}, descendants(duplicate_id, node_id) AS ( \
             SELECT d.id, child.id FROM dup d JOIN {orgs} child \
               ON child.parent_id = d.id \
             UNION \
             SELECT ds.duplicate_id, child.id FROM descendants ds \
             JOIN {orgs} child ON child.parent_id = ds.node_id \
         ) \
         UPDATE {orgs} survivor SET parent_id = NULL \
         FROM dup d \
         JOIN descendants ds ON ds.duplicate_id = d.id \
         WHERE survivor.id = d.survivor_id AND ds.node_id = survivor.id",
    );
    execute(conn, sql).await?;

    let sql = format!(
        "{duplicate_cte} \
         UPDATE {orgs} child SET parent_id = d.survivor_id \
         FROM dup d WHERE child.parent_id = d.id AND child.id <> d.survivor_id",
    );
    execute(conn, sql).await?;

    let sql = format!(
        "{duplicate_cte} \
         UPDATE {users} u SET org_id = d.survivor_id \
         FROM dup d WHERE u.org_id = d.id",
    );
    execute(conn, sql).await?;

    if include_role_orgs {
        let sql = format!(
            "{duplicate_cte} \
             INSERT INTO {role_orgs} (role_id, org_id) \
             SELECT DISTINCT r.role_id, d.survivor_id \
             FROM {role_orgs} r JOIN dup d ON r.org_id = d.id \
             ON CONFLICT DO NOTHING",
        );
        execute(conn, sql).await?;

        let sql = format!(
            "{duplicate_cte} \
             DELETE FROM {role_orgs} r USING dup d \
             WHERE r.org_id = d.id",
        );
        execute(conn, sql).await?;
    }

    let sql = format!(
        "{duplicate_cte} \
         DELETE FROM {orgs} o USING dup d WHERE o.id = d.id"
    );
    execute_and_warn(conn, schema, "orgs", "merge duplicate org codes", sql).await?;
    Ok(())
}

async fn cleanup_orphans<C: ConnectionTrait>(
    conn: &C,
    schema: &str,
    user_table: &str,
) -> Result<(), sea_orm::DbErr> {
    for (relation, parent_column, parent_table, other_parent_column, other_parent_table) in [
        ("user_roles", "user_id", user_table, "role_id", "roles"),
        ("role_menus", "role_id", "roles", "menu_id", "public.menus"),
        ("role_orgs", "role_id", "roles", "org_id", "orgs"),
    ] {
        let relation_name = qualified(schema, relation);
        let parent_ref = if other_parent_table.contains('.') {
            other_parent_table.to_string()
        } else {
            qualified(schema, other_parent_table)
        };
        let sql = format!(
            "DELETE FROM {relation_name} r \
             WHERE NOT EXISTS ( \
                 SELECT 1 FROM {parent} p WHERE p.id = r.{parent_column} \
             ) OR NOT EXISTS ( \
                 SELECT 1 FROM {parent_ref} p WHERE p.id = r.{other_parent_column} \
             )",
            relation_name = relation_name,
            parent = qualified(schema, parent_table),
            parent_column = quote_identifier(parent_column),
            parent_ref = parent_ref,
            other_parent_column = quote_identifier(other_parent_column),
        );
        execute_and_warn(conn, schema, relation, "delete orphan relations", sql).await?;
    }

    let users = qualified(schema, user_table);
    let orgs = qualified(schema, "orgs");
    let sql = format!(
        "UPDATE {users} u SET org_id = NULL \
         WHERE u.org_id IS NOT NULL AND NOT EXISTS ( \
             SELECT 1 FROM {orgs} o WHERE o.id = u.org_id \
         )",
    );
    execute_and_warn(
        conn,
        schema,
        user_table,
        "clear missing org references",
        sql,
    )
    .await?;

    let sql = format!(
        "UPDATE {orgs} child SET parent_id = NULL \
         WHERE child.parent_id IS NOT NULL AND NOT EXISTS ( \
             SELECT 1 FROM {orgs} parent WHERE parent.id = child.parent_id \
         )",
    );
    execute_and_warn(conn, schema, "orgs", "clear missing parent references", sql).await?;
    Ok(())
}

async fn ensure_common_foreign_keys<C: ConnectionTrait>(
    conn: &C,
    schema: &str,
    user_table: &str,
) -> Result<(), sea_orm::DbErr> {
    ensure_foreign_key(
        conn,
        schema,
        user_table,
        &format!("{user_table}_org_fk"),
        &["org_id"],
        schema,
        "orgs",
        &["id"],
        "RESTRICT",
    )
    .await?;
    ensure_foreign_key(
        conn,
        schema,
        "orgs",
        "orgs_parent_fk",
        &["parent_id"],
        schema,
        "orgs",
        &["id"],
        "RESTRICT",
    )
    .await?;
    ensure_foreign_key(
        conn,
        schema,
        "user_roles",
        "user_roles_user_fk",
        &["user_id"],
        schema,
        user_table,
        &["id"],
        "CASCADE",
    )
    .await?;
    ensure_foreign_key(
        conn,
        schema,
        "user_roles",
        "user_roles_role_fk",
        &["role_id"],
        schema,
        "roles",
        &["id"],
        "CASCADE",
    )
    .await?;
    ensure_foreign_key(
        conn,
        schema,
        "role_menus",
        "role_menus_role_fk",
        &["role_id"],
        schema,
        "roles",
        &["id"],
        "CASCADE",
    )
    .await?;
    ensure_foreign_key(
        conn,
        schema,
        "role_orgs",
        "role_orgs_role_fk",
        &["role_id"],
        schema,
        "roles",
        &["id"],
        "CASCADE",
    )
    .await?;
    ensure_foreign_key(
        conn,
        schema,
        "role_orgs",
        "role_orgs_org_fk",
        &["org_id"],
        schema,
        "orgs",
        &["id"],
        "CASCADE",
    )
    .await?;
    ensure_foreign_key(
        conn,
        schema,
        "role_menus",
        "role_menus_menu_fk",
        &["menu_id"],
        "public",
        "menus",
        &["id"],
        "CASCADE",
    )
    .await
}

/// 实体元数据同步唯一索引前先清理历史数据，避免脏数据阻塞 ADD COLUMN / CREATE INDEX。
pub(crate) async fn prepare_public_integrity<C: ConnectionTrait>(
    conn: &C,
) -> Result<(), sea_orm::DbErr> {
    if table_exists(conn, "public", "platform_users").await? {
        clear_duplicate_optional_credentials(conn, "public", "platform_users").await?;
    }
    if table_exists(conn, "public", "platform_users").await?
        && table_exists(conn, "public", "orgs").await?
    {
        merge_duplicate_orgs(conn, "public", "platform_users", false).await?;
    }
    Ok(())
}

pub async fn ensure_public_integrity<C: ConnectionTrait>(conn: &C) -> Result<(), sea_orm::DbErr> {
    clear_duplicate_optional_credentials(conn, "public", "platform_users").await?;
    merge_duplicate_roles(conn, "public").await?;
    merge_duplicate_orgs(conn, "public", "platform_users", true).await?;
    cleanup_orphans(conn, "public", "platform_users").await?;

    ensure_unique_index(
        conn,
        "public",
        "platform_users",
        "platform_users_username_key",
        &["username"],
        None,
    )
    .await?;
    ensure_unique_index(
        conn,
        "public",
        "platform_users",
        "platform_users_email_key",
        &["email"],
        None,
    )
    .await?;
    ensure_unique_index(conn, "public", "roles", "roles_code_key", &["code"], None).await?;
    ensure_unique_index(conn, "public", "orgs", "orgs_code_key", &["code"], None).await?;
    ensure_unique_index(
        conn,
        "public",
        "platform_users",
        "platform_users_phone_key",
        &["phone"],
        Some("phone IS NOT NULL"),
    )
    .await?;
    ensure_common_foreign_keys(conn, "public", "platform_users").await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::errors::sql_state;
    use sea_orm::{DatabaseBackend, MockDatabase, TransactionTrait};

    #[test]
    fn identifiers_are_quoted() {
        assert_eq!(quote_identifier("acme"), "\"acme\"");
        assert_eq!(quote_identifier("a\"b"), "\"a\"\"b\"");
        assert_eq!(columns(&["id", "org_id"]), "\"id\", \"org_id\"");
    }

    fn mock_exec_results(count: usize) -> Vec<sea_orm::MockExecResult> {
        (0..count)
            .map(|_| sea_orm::MockExecResult {
                rows_affected: 1,
                ..Default::default()
            })
            .collect()
    }

    fn transaction_sql(db: sea_orm::DatabaseConnection) -> Vec<String> {
        db.into_transaction_log()
            .into_iter()
            .flat_map(|transaction| {
                transaction
                    .statements()
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    #[tokio::test]
    async fn duplicate_roles_are_merged_before_deleting_the_duplicate() {
        let db = MockDatabase::new(DatabaseBackend::Postgres)
            .append_exec_results(mock_exec_results(7))
            .into_connection();

        merge_duplicate_roles(&db, "public").await.unwrap();

        let sql = transaction_sql(db);
        let delete_roles = sql
            .iter()
            .position(|statement| statement.contains("DELETE FROM \"public\".\"roles\""))
            .expect("应删除重复角色");
        for (relation, other_column) in [
            ("user_roles", "user_id"),
            ("role_menus", "menu_id"),
            ("role_orgs", "org_id"),
        ] {
            let insert = sql
                .iter()
                .position(|statement| {
                    statement.contains(&format!("INSERT INTO \"public\".\"{relation}\""))
                })
                .expect("应合并重复角色关联");
            assert!(
                sql[insert].contains(&format!(
                    "SELECT DISTINCT d.survivor_id, r.\"{other_column}\""
                )),
                "{}",
                sql[insert]
            );
            let delete = sql
                .iter()
                .position(|statement| {
                    statement.contains(&format!("DELETE FROM \"public\".\"{relation}\""))
                })
                .expect("应删除重复角色关联");
            assert!(insert < delete && delete < delete_roles, "{sql:?}");
        }
    }

    #[tokio::test]
    async fn schema_scoped_org_cleanup_uses_single_schema_partition() {
        let db = MockDatabase::new(DatabaseBackend::Postgres)
            .append_exec_results(mock_exec_results(4))
            .into_connection();

        merge_duplicate_orgs(&db, "acme", "users", false)
            .await
            .unwrap();

        let sql = transaction_sql(db);
        assert!(sql.iter().any(|statement| {
            statement.contains("PARTITION BY code") && statement.contains("\"acme\".\"orgs\"")
        }));
        assert!(sql
            .iter()
            .any(|statement| statement.contains("UPDATE \"acme\".\"users\" u")));
    }

    async fn pg_exec<C: ConnectionTrait>(conn: &C, sql: String) -> Result<(), sea_orm::DbErr> {
        conn.execute_raw(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map(|_| ())
    }

    async fn pg_scalar<C: ConnectionTrait>(conn: &C, sql: String) -> anyhow::Result<i64> {
        let row = conn
            .query_one_raw(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await?
            .expect("标量查询应返回一行");
        Ok(row.try_get_by_index(0)?)
    }

    #[tokio::test]
    #[ignore = "真实 PostgreSQL 验收：设置 TEST_DATABASE_URL 后运行 --ignored"]
    async fn postgres_public_integrity_cleans_dirty_data_and_enforces_constraints(
    ) -> anyhow::Result<()> {
        let url = std::env::var("TEST_DATABASE_URL")
            .map_err(|_| anyhow::anyhow!("TEST_DATABASE_URL 未设置"))?;
        let conn = sea_orm::Database::connect(&url).await?;
        let txn = conn.begin().await?;
        pg_exec(&txn, "SELECT pg_advisory_xact_lock(852451905, 1)".into()).await?;
        for table in [
            "platform_users",
            "roles",
            "orgs",
            "user_roles",
            "role_menus",
            "role_orgs",
            "menus",
        ] {
            if table_exists(&txn, "public", table).await? {
                anyhow::bail!("public 完整性验收需要隔离的空测试库，已存在 public.{table}");
            }
        }
        for sql in [
            "CREATE TABLE public.menus (id bigint PRIMARY KEY)",
            "INSERT INTO public.menus (id) VALUES (1)",
            "CREATE TABLE public.platform_users (
             id bigint PRIMARY KEY, username text NOT NULL, email text, 
             phone text, org_id bigint, created_at timestamp NOT NULL)",
            "CREATE TABLE public.roles (
             id bigint PRIMARY KEY, code text NOT NULL, created_at timestamp NOT NULL)",
            "CREATE TABLE public.orgs (
             id bigint PRIMARY KEY, code text NOT NULL, parent_id bigint, created_at timestamp NOT NULL)",
            "CREATE TABLE public.user_roles (
             user_id bigint, role_id bigint, PRIMARY KEY (user_id, role_id))",
            "CREATE TABLE public.role_menus (
             role_id bigint, menu_id bigint, PRIMARY KEY (role_id, menu_id))",
            "CREATE TABLE public.role_orgs (
             role_id bigint, org_id bigint, PRIMARY KEY (role_id, org_id))",
        ] {
            pg_exec(&txn, sql.into()).await?;
        }
        pg_exec(
            &txn,
            "INSERT INTO public.platform_users (id, username, email, phone, org_id, created_at) VALUES  \
             (10, 'alice', 'same@example.com', '13800000000', 2, '2020-01-01'),  \
             (11, 'bob', 'same@example.com', '13800000000', 999, '2021-01-01')"
                .into(),
        )
        .await?;
        pg_exec(
            &txn,
            "INSERT INTO public.roles (id, code, created_at) VALUES  \
             (20, 'admin', '2020-01-01'), (21, 'admin', '2021-01-01')"
                .into(),
        )
        .await?;
        pg_exec(
            &txn,
            "INSERT INTO public.orgs (id, code, parent_id, created_at) VALUES  \
             (1, 'hq', 2, '2020-01-01'), (2, 'hq', NULL, '2021-01-01'),  \
             (3, 'child', 2, '2022-01-01')"
                .into(),
        )
        .await?;
        pg_exec(
            &txn,
            "INSERT INTO public.user_roles (user_id, role_id) VALUES  \
             (10, 20), (10, 21), (999, 20)"
                .into(),
        )
        .await?;
        pg_exec(
            &txn,
            "INSERT INTO public.role_menus (role_id, menu_id) VALUES  \
             (20, 1), (21, 1), (20, 999)"
                .into(),
        )
        .await?;
        pg_exec(
            &txn,
            "INSERT INTO public.role_orgs (role_id, org_id) VALUES  \
             (20, 1), (21, 1), (20, 99)"
                .into(),
        )
        .await?;

        ensure_public_integrity(&txn).await?;
        assert_eq!(
            pg_scalar(
                &txn,
                "SELECT count(*) FROM public.platform_users  \
                 WHERE id = 11 AND email IS NULL AND phone IS NULL AND org_id IS NULL"
                    .into(),
            )
            .await?,
            1
        );
        assert_eq!(
            pg_scalar(
                &txn,
                "SELECT org_id FROM public.platform_users WHERE id = 10".into()
            )
            .await?,
            1
        );
        assert_eq!(
            pg_scalar(
                &txn,
                "SELECT count(*) FROM public.roles WHERE code = 'admin'".into()
            )
            .await?,
            1
        );
        assert_eq!(
            pg_scalar(
                &txn,
                "SELECT count(*) FROM public.orgs  \
                 WHERE (id = 1 AND parent_id IS NULL) OR (id = 3 AND parent_id = 1)"
                    .into(),
            )
            .await?,
            2
        );
        for (table, condition) in [
            ("user_roles", "user_id = 10 AND role_id = 20"),
            ("role_menus", "role_id = 20 AND menu_id = 1"),
            ("role_orgs", "role_id = 20 AND org_id = 1"),
        ] {
            assert_eq!(
                pg_scalar(
                    &txn,
                    format!("SELECT count(*) FROM public.{table} WHERE {condition}"),
                )
                .await?,
                1,
                "{table} 合并后应保留正确关联: {condition}"
            );
            assert_eq!(
                pg_scalar(&txn, format!("SELECT count(*) FROM public.{table}")).await?,
                1
            );
        }
        assert_eq!(
            pg_scalar(
                &txn,
                "SELECT count(*) FROM pg_index i JOIN pg_class c ON c.oid = i.indrelid  \
                 JOIN pg_namespace n ON n.oid = c.relnamespace  \
                 WHERE n.nspname = 'public' AND c.relname IN ('platform_users', 'roles', 'orgs')  \
                   AND i.indisunique AND NOT i.indisprimary"
                    .into(),
            )
            .await?,
            5
        );
        assert_eq!(
            pg_scalar(
                &txn,
                "SELECT count(*) FROM pg_constraint c  \
                 JOIN pg_class t ON t.oid = c.conrelid  \
                 JOIN pg_namespace n ON n.oid = t.relnamespace  \
                 WHERE n.nspname = 'public' AND c.contype = 'f'"
                    .into(),
            )
            .await?,
            8
        );
        for (sql, state) in [
            (
                "INSERT INTO public.platform_users (id, username, created_at)  \
                 VALUES (13, 'alice', now())",
                "23505",
            ),
            (
                "INSERT INTO public.platform_users (id, username, phone, created_at)  \
                 VALUES (14, 'carol', '13800000000', now())",
                "23505",
            ),
            (
                "INSERT INTO public.roles (id, code, created_at) VALUES (23, 'admin', now())",
                "23505",
            ),
            (
                "INSERT INTO public.orgs (id, code, created_at) VALUES (5, 'hq', now())",
                "23505",
            ),
            ("INSERT INTO public.user_roles VALUES (999, 20)", "23503"),
            ("INSERT INTO public.role_menus VALUES (20, 999)", "23503"),
            (
                "UPDATE public.platform_users SET org_id = 999 WHERE id = 10",
                "23503",
            ),
        ] {
            let savepoint = txn.begin().await?;
            let error = pg_exec(&savepoint, sql.into())
                .await
                .expect_err("约束应拒绝写入");
            assert_eq!(sql_state(&error).as_deref(), Some(state), "{error}");
            savepoint.rollback().await?;
        }
        txn.rollback().await?;
        Ok(())
    }
}
