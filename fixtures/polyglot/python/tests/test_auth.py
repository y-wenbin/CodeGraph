from app.auth import authenticate_user


def test_authenticate_user():
    assert authenticate_user("u-42") is True
