use sqlx::FromRow;

use crate::{Error, Sha256Hash, Store};

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct User {
    pub id: i64,
    /// The user's name on GitHub.
    pub login: String,
}

impl Store {
    /// Returns the user with this GitHub account, after creating or renaming it if needed.
    pub async fn sign_in(&self, github_id: i64, login: &str) -> Result<User, Error> {
        sqlx::query_as(
            "INSERT INTO users (github_id, login) VALUES ($1, $2)
             ON CONFLICT (github_id) DO UPDATE SET login = excluded.login
             RETURNING id, login",
        )
        .bind(github_id)
        .bind(login)
        .fetch_one(&self.pool)
        .await
    }

    /// Opens a session. The caller keeps the key; only its hash is stored.
    pub async fn create_session(
        &self,
        user: i64,
        key_hash: &Sha256Hash,
        seconds: i32,
    ) -> Result<(), Error> {
        // Nobody else cleans up, and there are few logins.
        sqlx::query("DELETE FROM sessions WHERE expires_at < now()")
            .execute(&self.pool)
            .await?;
        sqlx::query(
            "INSERT INTO sessions (key_hash, user_id, expires_at)
             VALUES ($1, $2, now() + make_interval(secs => $3))",
        )
        .bind(key_hash.as_slice())
        .bind(user)
        .bind(f64::from(seconds))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Returns the user of a session that has not expired.
    pub async fn session_user(&self, key_hash: &Sha256Hash) -> Result<Option<User>, Error> {
        sqlx::query_as(
            "SELECT users.id, users.login FROM sessions JOIN users ON users.id = user_id
             WHERE key_hash = $1 AND expires_at > now()",
        )
        .bind(key_hash.as_slice())
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn delete_session(&self, key_hash: &Sha256Hash) -> Result<(), Error> {
        sqlx::query("DELETE FROM sessions WHERE key_hash = $1")
            .bind(key_hash.as_slice())
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
