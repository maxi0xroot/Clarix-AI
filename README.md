<div align="center">

# Clarix AI

**Air-Gapped Zero-Trust AI Agent & Desktop Platform**

*Run autonomous AI workflows on sensitive local documents with zero external egress.*

[![Desktop: Tauri v2](https://img.shields.io/badge/Desktop-Tauri_v2-2563ff.svg)](src-tauri/)
[![Frontend: React + Vite](https://img.shields.io/badge/Frontend-React_18_%2B_Vite-10b981.svg)](frontend/)
[![Backend: FastAPI](https://img.shields.io/badge/Backend-FastAPI_%2B_SQLite-0ea5e9.svg)](backend/)
[![Security: Air--Gapped](https://img.shields.io/badge/Security-Air--Gapped_Zero--Trust-0f172a.svg)](readme/docs/SECURITY_POLICIES.md)

</div>

---

## Architecture

```mermaid
flowchart LR
  UI["Clarix AI UI<br/>React + Vite / Tauri v2"] -->|"Loopback HTTP"| API["Zero-Trust Harness (:8000)<br/>FastAPI • Guard • Verifier"]
  UI -->|"Loopback HTTP"| NET["NetworkOps Lab (:8080)<br/>Telemetry & Diagnostics"]
  API -->|"127.0.0.1:11434"| LLM["Local Ollama LLM"]
  API --> TOOLS["Sandboxed Tools & Local RAG"]
  API --> LEDGER[("SQLite + HMAC-SHA256 Audit")]
```

---

## Key Capabilities

- **Physical & Socket Air-Gap (`POL-001`)**: Loopback-only networking with in-process egress blocking.
- **Controlled Agent Cockpit**: `Researcher`, `Analyst`, and `Operator` roles with **Plan-Then-Act** human approvals and **ReAct** execution budgets.
- **Prompt Injection & Evidence Verification**: Multi-layer ingress scanning and claim-level citation checks.
- **Tamper-Evident Audit Ledger (`POL-006`)**: Keyed HMAC-SHA256 hash chain, external anchor, and SQLite immutability triggers.
- **Native Desktop App (`Tauri v2`)**: Bundled `Clarix AI` desktop app managing local FastAPI sidecars, strict CSP, and clean shutdown.

---

## Project Layout

```text
Clarix-AI/
├── frontend/    # React 18 + TypeScript + Vite console UI
├── backend/     # FastAPI zero-trust harness, NetworkOps API & pytest suite
├── src-tauri/   # Tauri v2 desktop wrapper, sidecars, icons & installers
└── readme/      # Full guide, architecture diagrams, PDFs & docs
```

---

## Quick Start

### Web Mode (Frontend + Backend)
```bash
./start-all.sh
```

### Desktop App (Tauri v2)
```bash
cd frontend
npm install
npm run tauri:dev      # Development window
npm run tauri:build    # Production desktop bundle
```

---

## Documentation

Full guides, security policies, architecture specs, and demo walkthroughs are in [`readme/`](readme/README.md).
