use rusqlite::Connection;

use crate::domain::error::DomainError;

const MIGRATION_0001: &str = include_str!("sql/0001_initial_schema.sql");
const MIGRATION_0002: &str = include_str!("sql/0002_console_environments.sql");
const MIGRATION_0003: &str = include_str!("sql/0003_console_profiles_and_runtime.sql");
const MIGRATION_0004: &str = include_str!("sql/0004_trophy_sets_and_hidden.sql");
const MIGRATION_0005: &str = include_str!("sql/0005_universal_xbox_live.sql");
const MIGRATION_0006: &str = include_str!("sql/0006_xbox_connected_ecosystem.sql");
const MIGRATION_0007: &str = include_str!("sql/0007_xbox_lan_network.sql");
const MIGRATION_0008: &str = include_str!("sql/0008_phase7_avatar_party_beacons.sql");
const MIGRATION_0009: &str = include_str!("sql/0009_xbox_achievements_system.sql");
const MIGRATION_0010: &str = include_str!("sql/0010_xbox_marketplace_phase_c.sql");
const MIGRATION_0011: &str = include_str!("sql/0011_etapa1_avatar_party_notifications.sql");
const MIGRATION_0012: &str = include_str!("sql/0012_etapa3_multiplayer_sessions_invites_relay.sql");
pub const LATEST_SCHEMA_VERSION: i64 = 12;

fn run_transactional_migration(
    conn: &mut Connection,
    target_version: i64,
    label: &str,
    sql: &str,
) -> Result<(), DomainError> {
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| DomainError::Database(format!("failed to begin {label} tx: {e}")))?;

    tx.execute_batch(sql)
        .map_err(|e| DomainError::Database(format!("{label} failed: {e}")))?;

    tx.pragma_update(None, "user_version", target_version)
        .map_err(|e| DomainError::Database(format!("failed to update user_version: {e}")))?;

    let fk_violations: i64 = tx
        .prepare("PRAGMA foreign_key_check;")
        .and_then(|mut s| {
            s.query_map([], |_| Ok(1i64))
                .map(|rows| rows.count() as i64)
        })
        .map_err(|e| DomainError::Database(format!("foreign_key_check failed: {e}")))?;

    if fk_violations > 0 {
        return Err(DomainError::Database(format!(
            "{label} aborted with {fk_violations} foreign key violations"
        )));
    }

    let quick: String = tx
        .query_row("PRAGMA quick_check;", [], |row| row.get(0))
        .map_err(|e| DomainError::Database(format!("quick_check failed during {label}: {e}")))?;
    if quick != "ok" {
        return Err(DomainError::Database(format!(
            "{label} aborted because PRAGMA quick_check returned: {quick}"
        )));
    }

    tx.commit()
        .map_err(|e| DomainError::Database(format!("failed to commit {label}: {e}")))?;
    Ok(())
}

pub fn check_schema_version_compatible(conn: &Connection) -> Result<i64, DomainError> {
    let current_version: i64 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .map_err(|e| DomainError::Database(format!("failed to read user_version: {e}")))?;

    if current_version > LATEST_SCHEMA_VERSION {
        return Err(DomainError::Validation(format!(
            "database schema version {current_version} is newer than supported version {LATEST_SCHEMA_VERSION}; refusing to open without modifying database"
        )));
    }

    Ok(current_version)
}

pub fn apply_migrations(conn: &mut Connection) -> Result<i64, DomainError> {
    let mut current_version = check_schema_version_compatible(conn)?;

    if current_version < 1 {
        run_transactional_migration(conn, 1, "migration 0001", MIGRATION_0001)?;
        current_version = 1;
    }

    if current_version < 2 {
        run_transactional_migration(conn, 2, "migration 0002", MIGRATION_0002)?;
        current_version = 2;
    }

    if current_version < 3 {
        run_transactional_migration(conn, 3, "migration 0003", MIGRATION_0003)?;
        current_version = 3;
    }

    if current_version < 4 {
        run_transactional_migration(conn, 4, "migration 0004", MIGRATION_0004)?;
        current_version = 4;
    }

    if current_version < 5 {
        run_transactional_migration(conn, 5, "migration 0005", MIGRATION_0005)?;
        current_version = 5;
    }

    if current_version < 6 {
        run_transactional_migration(conn, 6, "migration 0006", MIGRATION_0006)?;
        current_version = 6;
    }

    if current_version < 7 {
        run_transactional_migration(conn, 7, "migration 0007", MIGRATION_0007)?;
        current_version = 7;
    }

    if current_version < 8 {
        run_transactional_migration(conn, 8, "migration 0008", MIGRATION_0008)?;
        current_version = 8;
    }

    if current_version < 9 {
        run_transactional_migration(conn, 9, "migration 0009", MIGRATION_0009)?;
        current_version = 9;
    }

    if current_version < 10 {
        run_transactional_migration(conn, 10, "migration 0010", MIGRATION_0010)?;
        current_version = 10;
    }

    if current_version < 11 {
        run_transactional_migration(conn, 11, "migration 0011", MIGRATION_0011)?;
        current_version = 11;
    }

    if current_version < 12 {
        run_transactional_migration(conn, 12, "migration 0012", MIGRATION_0012)?;
    }

    conn.query_row("PRAGMA user_version;", [], |row| row.get(0))
        .map_err(|e| DomainError::Database(format!("failed to confirm user_version: {e}")))
}
