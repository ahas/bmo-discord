[English](README.md) | [한국어](README.ko.md) | **日本語** | [简体中文](README.zh-CN.md)

# discord

Discord チャットプロバイダ `bmo-discord` です。基盤ライブラリ `bmo-chat` のチャットプロトコルを通じて、チャットの
receiver に対して Discord として振る舞います。読み取りモード、できること、部屋で使うダイアレクトを宣言し、ボット
アカウントで部屋を読み、宣言した動詞を送信し、部屋での発言を receiver に渡します。各人のアカウントは、
その人自身のノードで `human-reader` と `human-avatar` の声として話し、誰でも同じ扱いです。Discord の規約が
ユーザーアカウントの自動化を禁じているため、エージェント用に作ったアカウントは運用しません。

## テストとテストアカウント

- **テストが確かめる内容**は、`docs/discord.md` の「Tests」と `docs/people.md` の「Tests」に記されています。
- **testbed の `personal-data` チェックは追跡中のすべてのファイルを読み**、メールアドレス、ホームパス、電話番号、
  トークン、プライベートネットワークアドレスを探し、見つかったものごとにファイル、行、種類を示します
  (`PERSONAL-DATA.md`)。
- **Discord のテストアカウントは接続されていない**ため、ここにあるものは実際の Discord サーバーでは一度も試されて
  いません。

## 構成

| フォルダ | 内容 |
|---|---|
| `src/` | サービス自身のパッケージ:宣言、`discord-markdown` ダイアレクト、プロトコルのルート、receiver との接続、生成された gateway クライアント(`seam.rs`) |
| `gateway/` | gateway。ボットアカウントのソケット、REST 呼び出し、プロバイダの番号ストア、生成されたサービスクライアント(`seam.ts`)を持つ bun パッケージで、テストは `gateway/tests/` にあります |
| `policy/` | プロバイダの固定値:機能、`own-account` モードを非対応と宣言する際の規約の文言、番号の範囲、ダイアレクトの上限と書き方の一文 |
| `lang/` | このプロバイダが描く、人が読む文言:プラットフォームのラベルと、メッセージを渡すときに付けるマーク |
| `ops/` | 人のノードへ運ぶプログラムを Linux と Windows 用に作ってリリースに収める `person-build.sh` |
| `tools/` | `docs/openapi.json` から両方のクライアントを生成する `generate.ts` |
| `deploy/` | デプロイがリンクする二つのサービスユニット:Rust のサービスと bun の gateway |
| `tests/` | サービス唯一のテストハーネス `tests/main.rs` とそのモジュール:スタンドインの gateway(`stand_in.rs`)と`agency/machines` のスタンドインを相手にする宣言、部屋モード、ヒアリング、health、ドキュメント送信、メンバー、人の道路的な呼び出しのテスト、プログラムをスタンドインの Discord で直接動かすテストとアカウントの間隔のテスト |
| `docs/` | プロバイダが行うことの正式な記述 |

ルートには、サービス唯一のパッケージの Cargo マニフェスト、`testbed.toml`
(このリポジトリをどうテスト・チェック・ビルド・デプロイするかの testbed 向け宣言)、testbed のチェックが読む韓国語
台帳、`settings.example.env`(両プロセスが読むすべての設定と中立的な例の値)、`PERSONAL-DATA.md`(ここに決して
置いてはならない個人データ)、`install.toml`(新しいマシンへのインストールに必要なものの宣言で、`bmo install` が読みます)、`rustfmt.toml`、`CLAUDE.md` があります。

## ドキュメント

| ドキュメント | 内容 |
|---|---|
| `docs/api.md` | プロバイダの固定 API:ワイヤーフォーマット、リソース、ルート、コード |
| `docs/openapi.json` | 同じ API を OpenAPI 3.1 で記述したもので、両方のクライアントはここから生成されます |
| `docs/boundary-api.md` | 境界:提供するルート、receiver 側への呼び出し、サービスと gateway の継ぎ目、設定、クライアント |
| `docs/discord.md` | プロバイダ:宣言、ソケット、どのアカウントが部屋に応答するか、動詞、ダイアレクト、番号付け、拒否 |
| `docs/people.md` | 本人の Discord アカウント:どの呼び出しがそれを使うか、ノードへ運ぶプログラム、本人が設定する資格情報、アカウントの間隔、その部屋と人の番号付け、ソケットに戻ってくる行 |
| `PERSONAL-DATA.md` | ここに決して置いてはならない個人データと、それを守るチェック |

## バージョン

- **バージョンはセット全体のものです。** ビルド時に git タグから読み取り、パッケージのバージョンと gateway の
  `package.json` のバージョンは動かないプレースホルダーです。
- **バージョンはオーナーが宣言したリリースでのみ変わります。** bmo-chat の `docs/conventions.md` 「Versions」に
  記されているとおりです。コミット、デプロイ、修正、契約の変更では変わらず、デプロイはコミットで区別します。

## ビルドチェック

Cargo は testbed の Cargo 動詞を通じて実行され、共有のビルドディレクトリひとつでビルドします。インストール済みの
testbed に独自の Cargo 動詞がない場合は、`bmo cargo` が同じ動詞を担います。

```sh
bmo cargo check --all-targets
bmo cargo clippy --all-targets -- -D warnings
bmo cargo fmt --check
```

gateway の型は `gateway/` でチェックします。

```sh
bun install
./node_modules/.bin/tsc --noEmit
```

二つの継ぎ目クライアントは `docs/openapi.json` から生成されます。このドキュメントを変更したら再生成します。

```sh
bun tools/generate.ts
```
