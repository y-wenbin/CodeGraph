from app.repo import UserRepository


def authenticate_user(user_id: str) -> bool:
    """Validates that a user exists in the users table."""
    repo = UserRepository()
    user = repo.get_user(user_id)
    return bool(user)


@app.get("/api/users/{user_id}")
def get_user_endpoint(user_id: str) -> dict:
    ok = authenticate_user(user_id)
    return {"ok": ok}
