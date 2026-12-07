"""Standalone entrypoint for Clarix NetworkOps FastAPI sidecar."""
import multiprocessing
import os
import uvicorn

from networkops.main import app

if __name__ == "__main__":
    multiprocessing.freeze_support()
    host = os.environ.get("CLARIX_NETWORK_HOST", "127.0.0.1")
    port = int(os.environ.get("CLARIX_NETWORK_PORT", "8080"))
    uvicorn.run(app, host=host, port=port, log_level="info", server_header=False)
