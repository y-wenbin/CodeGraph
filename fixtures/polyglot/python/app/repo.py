class BaseRepository:
    """Base database repository abstraction."""

    def fetch_one(self, table: str, row_id: str) -> dict:
        return {"table": table, "id": row_id}


class UserRepository(BaseRepository):
    """Handles persistence for user records."""

    def get_user(self, user_id: str) -> dict:
        query = "SELECT id, email FROM users WHERE id = :id"
        return self.fetch_one("users", user_id)
