# Orbit

[English](../README.md) | [ไทย](README.th.md) | [简体中文](README.zh-CN.md) | 日本語

Orbit は Windows 用の円形メニューです。どの画面でも、設定したマウスボタンやキーを押して
8 方向のいずれかに動かすと、その方向に割り当てた操作を実行します。

<img src="images/demo.gif" alt="トリガーを押し続けるとメニューが開き、グループで止めると 2 つ目のメニューが開き、Terminal で離すと起動する" width="640">

## できること

- 各方向に、Web サイト・アプリ・フォルダーを開く、ホットキーを押す、テキストを貼り付ける、のいずれかを割り当てられます。音量の調整、メディアの操作、スクリーンショット、PC のロックも可能です。
- グループ（Group）は 2 つ目のメニューを開きます。Hold モードでは少し止め、Toggle モードではクリックします。2 つ目のメニューの中央で元のメニューに戻れます。
- 音量と曲送りの項目は、Toggle モードではメニューを閉じないので続けて押せます。音量の項目は、押し続けるかホイールを回すと連続して調整できます。
- 1 つの方向で最大 10 ステップを順番に実行できます。作業に必要なものをまとめて開くときなどに使えます。
- 貼り付けるテキストには `{date}`、`{time}`、`{clipboard}` を使えます。
- 呼び出し方法は、左 + 右クリック、右ダブルクリック、中央ボタン、サイドボタン、
  Ctrl / Alt / Shift とマウスボタンの組み合わせ、キーボードショートカットから選べます。
  修飾キーとマウスボタンは、どちらを先に押しても動作します。
- Hold モードはボタンを離すと実行します。Toggle モードはクリックするまで開いたままです。どちらも Esc で閉じます。Toggle モードでは Alt を軽く押しても閉じます。
- 特定のアプリを使っている間だけ別の操作に切り替えるプロファイルを作れます。ゲームなど、指定したアプリで Orbit を無効にすることもできます。

<img src="images/actions.png" alt="Actions ページ。3x3 のグリッドに方向ごとの操作が並ぶ" width="720">

<img src="images/settings.png" alt="Settings ページ。呼び出し方法、方向の数、半径、アニメーション速度を設定する" width="720">

画像はサンプル設定です。アプリの表示言語は現在英語のみです。

## インストール

[最新リリース](https://github.com/babybank25/orbit/releases/latest)から zip をダウンロードし、展開して `Orbit.exe` を実行します。インストールは不要です。
64 ビット版の Windows 10 または 11 と [WebView2 ランタイム](https://developer.microsoft.com/microsoft-edge/webview2/)が必要です。
exe にはコード署名がないため、初回起動時に Windows SmartScreen の警告が表示されることがあります。

### ソースからビルドする

さらに次のものが必要です。

- [Node.js](https://nodejs.org/) 20 以降
- MSVC ツールチェーンの [Rust](https://rustup.rs/) 安定版
- Visual Studio 2022 または Build Tools（「C++ によるデスクトップ開発」を選択）

```powershell
npm ci
npm run build:release
```

`src-tauri\target\release\Orbit.exe` が生成されます。インストールせずにそのまま実行できます。
Git Bash でリンクに失敗する場合は「Developer PowerShell for VS 2022」を使ってください。
Git Bash の `link` コマンドが MSVC のリンカーより優先されるためです。

ビルドしたファイルを配布するときは、必ず `build:release` を使ってください。
Windows のユーザー名を含むローカルパスを exe から取り除きます。

## 設定

設定は `%APPDATA%\Orbit\config.json` に保存され、Actions ページから書き出しと読み込みができます。
アプリとフォルダーのパスには `%USERPROFILE%\Downloads` のような環境変数を使えるので、同じ設定を複数の PC で使えます。

Orbit 0.1.1 以前は、グループ、複数ステップ、システムコマンドを含む設定を読み込めません。初期設定に戻り、元のファイルは `config.corrupt.json` に残ります。

書き出した設定には、貼り付け用テキストを含め、入力した内容がすべて入っています。共有する前に確認してください。

## プライバシー

Orbit にアカウント機能はなく、利用状況の収集もしません。ただし、次の点に注意してください。

- 呼び出し操作を検出するため、マウスとキーボードのグローバルフックを使います。入力内容は記録しません。
- Web サイトを追加すると、そのページ、アイコン、プレビュー画像をダウンロードし、`%APPDATA%\Orbit\previews` に保存します。アプリのアイコンも同じ場所に保存します。
- スタイルとフォントは同梱しているため、画面はオフラインでも表示できます。
- `%APPDATA%\Orbit\logs` のログには、操作名、Web アドレス、アプリ名、ローカルパスが含まれることがあります。issue に添付する前に確認してください。

## 開発

```powershell
npm run tauri dev
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

コードの構成は[英語版 README](../README.md#development) を参照してください。

## ライセンス

Copyright 2026 Anukul Kankarn. [Apache License 2.0](../LICENSE) で公開しています。

商用を含め、使用、変更、再配布ができます。再配布する場合は、ライセンスを添付し、
著作権表示と [NOTICE](../NOTICE) のクレジットを残し、変更したファイルを明示してください。
