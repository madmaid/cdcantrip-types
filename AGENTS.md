# cdcantrip-protocol

cdcantrip（CD リッパー）のエージェントプロトコルの共有型ライブラリ（cdcantrip と cdcantripd が依存する）。依存は serde 程度に保ち、I/O・非同期ランタイム・フレームワークに依存しない。

## 仕様

仕様は cdcantrip リポジトリの `.claude/rules/` を正とする（3 リポジトリで共通）。実装・議論を始める前に参照する。

* 入口: cdcantrip の `AGENTS.md` と `.claude/rules/implementation-plan/index.md`
* 実装の進め方: `.claude/rules/implementation-plan/roadmap.md`
* リポジトリ構成・バージョンの扱い: `.claude/rules/implementation-plan/repositories.md`

手元では `../cdcantrip` に cdcantrip リポジトリを置く前提とする。
