FROM rust:1.100.1-slim-bookworm AS builder
WORKDIR /build
RUN apt-get update && apt-get install -y --no-install-recommends cmake g++ make && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates/ crates/
COPY skills/ skills/
COPY evaluation/cases.json evaluation/cases.json
RUN cargo build --release --locked --bin revayat-novel && install -Dm755 target/release/revayat-novel bin/revayat-novel

FROM debian:bookworm-slim
WORKDIR /opt/revayat-novel
COPY --from=builder /build/bin/revayat-novel /usr/local/bin/revayat-novel
COPY --from=builder /build/skills/ skills/
COPY --from=builder /build/evaluation/cases.json evaluation/cases.json
COPY plugin.json ./
COPY gemini-extension.json ./
COPY .agents/plugins/marketplace.json .agents/plugins/
COPY .antigravity-plugin/plugin.json .antigravity-plugin/
COPY .claude-plugin/marketplace.json .claude-plugin/
COPY .claude-plugin/plugin.json .claude-plugin/
COPY .codex-plugin/plugin.json .codex-plugin/
COPY .copilot-plugin/plugin.json .copilot-plugin/
COPY .cursor-plugin/marketplace.json .cursor-plugin/
COPY .cursor-plugin/plugin.json .cursor-plugin/
COPY .devin-plugin/plugin.json .devin-plugin/
COPY .hermes-plugin/INSTALL.md .hermes-plugin/
COPY .hermes-plugin/plugin.yaml .hermes-plugin/
COPY .kimi-plugin/plugin.json .kimi-plugin/
COPY .muse-plugin/marketplace.json .muse-plugin/
COPY .muse-plugin/plugin.json .muse-plugin/
COPY .opencode/INSTALL.md .opencode/
COPY .pi/extensions/INSTALL.md .pi/extensions/
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/revayat-novel"]
