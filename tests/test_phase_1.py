"""Route smoke tests for the Phase 1 API skeleton."""

from fastapi.testclient import TestClient
import pytest

from meshpilot.api.app import app


@pytest.mark.parametrize(
    ("method", "path", "body"),
    [
        ("post", "/api/search", {}),
        ("get", "/api/search/cache", None),
        ("post", "/api/files/upload", None),
        ("get", "/api/files", None),
        ("get", "/api/files/collections", None),
        ("delete", "/api/files/document-1", None),
        ("get", "/api/memory", None),
        ("post", "/api/memory", {}),
        ("put", "/api/memory/fact-1", {}),
        ("delete", "/api/memory/fact-1", None),
        ("get", "/api/stats", None),
        ("get", "/api/health", None),
    ],
)
def test_phase_one_route_returns_not_implemented(method: str, path: str, body: dict | None) -> None:
    with TestClient(app) as client:
        response = getattr(client, method)(path, json=body) if body is not None else getattr(client, method)(path)
    assert response.status_code == 200
    assert response.json() == {"status": "not_implemented"}


def test_home_page_is_available() -> None:
    with TestClient(app) as client:
        response = client.get("/")
    assert response.status_code == 200
    assert "MeshPilot" in response.text
