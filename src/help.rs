use std::io::{self, IsTerminal};

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Padding, Paragraph, Wrap},
};
use unicode_width::UnicodeWidthStr;

use crate::cli::{HelpArgs, HelpTopic};

const ACCENT: Color = Color::Cyan;
const EMPHASIS: Color = Color::Yellow;
const COMMAND: Color = Color::Green;

struct Topic {
    slug: &'static str,
    title: &'static str,
    summary: &'static str,
    body: &'static str,
}

const TOPICS: &[Topic] = &[
    Topic {
        slug: "quick",
        title: "まずはここ",
        summary: "忘れたときの最短復帰",
        body: r#"# dirpを一言で

ディレクトリを眺め、次の一操作へつなぐコマンドです。
通常の一覧はすぐ終了し、操作が必要なときだけ小さな選択UIを開きます。

## まず覚える5個

$ dirp
  カレントディレクトリを見やすく一覧表示します。

$ dirp view
  ファイルを選び、pagerで読みます。

$ dirp edit
  ファイルを選び、エディタで開きます。

$ dirp open
  ファイルまたはディレクトリをOSの関連付けで開きます。

$ dirp pick .
  カレントディレクトリの絶対パスをクリップボードへコピーします。

## パスが分かっている場合

$ dirp view README.md
$ dirp edit Cargo.toml
$ dirp open target/
$ dirp pick src/main.rs

パスを渡すとpickerを省略して、対象を直接処理します。

## パスが分からない場合

view / edit / open / pick の引数を省略してください。
現在のディレクトリから候補を表示し、文字入力で絞り込めます。

忘れたら、また dirp help を開けば大丈夫です。"#,
    },
    Topic {
        slug: "listing",
        title: "一覧表示",
        summary: "llの代わりとして使う",
        body: r#"# 一覧表示

$ dirp [PATH]

PATHを省略すると、現在のディレクトリを表示します。
ファイルを指定した場合は、そのファイル1件の情報を表示します。

## 例

$ dirp
$ dirp src
$ dirp Cargo.toml

## オプション

$ dirp -h
$ dirp --hide
  ドットファイルやWindowsのhidden属性を持つ項目を隠します。

無印のdirpは、エンジニアが設定ファイルを見落とさないよう、
.git、.env、.configなども含めて表示するのが既定動作です。

$ dirp --exact-time
  「12m ago」の代わりに「2026-07-31 07:00」で表示します。

$ dirp -h --exact-time src
  オプションは組み合わせられます。

短い-hはhide専用です。短いコマンド一覧は dirp --help、
詳細マニュアルは dirp help で開きます。

## 表示内容

T
  d はディレクトリ、- は通常ファイル、l はsymlink、? はその他です。

NAME
  ディレクトリには /、symlinkには @ を付けます。

SIZE
  ファイルサイズを読みやすい単位で表示します。

MODIFIED
  既定では相対時間、--exact-timeではローカルの正確な時刻です。

ACCESS
  Unixでは rwxr-xr-x 0755、Windowsではread-onlyやhiddenなどを表示します。

## 注意

先頭の合計サイズは、表示中の通常ファイルだけを合計します。
ディレクトリ内を再帰走査して容量を計算するものではありません。
端末幅が狭い場合、ACCESS、MODIFIEDの順で列を省略します。
WindowsのメタデータAPIを失敗させるNULデバイス名（nul、NUL.txtなど）は、
メタデータへ触れる前に一覧とpickerの両方から除外します。"#,
    },
    Topic {
        slug: "choosing",
        title: "選択UI",
        summary: "名前を覚えていなくても探す",
        body: r#"# fuzzy picker

アクションにPATHを渡さないと、軽量な選択UIが開きます。

$ dirp view
$ dirp edit
$ dirp open
$ dirp pick

## picker内の操作

文字入力
  候補をあいまい検索します。「rdme」でもREADME.mdに一致できます。

↑ / ↓
  候補を移動します。

Enter
  現在の候補を決定します。

Esc / Ctrl+C
  何もせずキャンセルします。

## 別のディレクトリから選ぶ

$ dirp edit --in src
$ dirp pick --in target --all

--in DIR は、pickerの起点を変更します。
明示的なPATHと --in は同時に指定できません。

## 現在の範囲

pickerは指定ディレクトリの直下、一階層だけを表示します。
viewとeditではファイルだけ、openとpickではディレクトリも候補になります。
深い場所を探す場合は --in で対象範囲を絞ってください。"#,
    },
    Topic {
        slug: "marks",
        title: "ブックマーク移動",
        summary: "よく使うディレクトリへ一手で移動",
        body: r#"# mark

よく使うディレクトリを名前付きで保存し、軽量pickerから移動します。

$ dirp mark .
  現在のディレクトリを、ディレクトリ名を使って登録します。

$ dirp mark D:\scripts --name プロジェクト
  別のディレクトリを任意の名前で登録します。

$ dirp mark
  登録済みの移動先をインラインpickerで表示します。

文字入力で絞り込み、Enterで選択、Escでキャンセルできます。
missingになったブックマークは移動一覧から除外されます。

## 親シェルを移動する仕組み

実行ファイルは親シェルの現在位置を直接変更できません。
install.ps1 -ShellIntegration が同名の薄いdirp関数を登録し、
pickerから返されたパスをPowerShellのSet-LocationまたはBashのcdへ渡します。

$ .\install.ps1 -ShellIntegration

設定後は、新しいPowerShellまたはWSLセッションでdirp markを実行してください。
それ以外のdirpコマンドは、ラッパーから実行ファイルへそのまま渡されます。

## 管理TUI

$ dirp mark --edit

a
  現在のディレクトリを追加します。

r / p / d
  名前変更、パス変更、削除です。

c / o
  パスをコピー、OSの関連付けで開きます。

変更はTUIを閉じると保存されます。存在しないパスはmissing表示のまま残ります。

## 保存先

Windowsは %APPDATA%\dirp\marks.json、Linux/WSLは
$XDG_CONFIG_HOME/dirp/marks.json（通常 ~/.config/dirp/marks.json）です。
WindowsとWSLのブックマークは、パス表現が異なるため別管理です。
DIRP_CONFIG_DIRを設定すると保存先を変更できます。"#,
    },
    Topic {
        slug: "actions",
        title: "見る・編集・開く",
        summary: "view / edit / openの違い",
        body: r#"# view

$ dirp view [PATH]

テキストファイルをpagerで表示します。PATH省略時はファイルを選択します。
TTYではpagerを使い、パイプ中はファイル内容をstdoutへ流します。

$ dirp view README.md --pager always
$ dirp view README.md --pager never

ディレクトリを指定した場合は、そのディレクトリをdirpで一覧表示します。
NULを含むファイルはbinaryと判断し、誤って端末へ流さないよう停止します。

## edit

$ dirp edit [PATH]

優先順位は VISUAL → EDITOR → OS既定値です。
Windowsではnotepad.exe、Unix系ではviを最後の候補にします。

$ dirp edit new-file.txt

明示パスの場合は、存在しないファイルもエディタへ渡せます。
親ディレクトリは存在している必要があります。

## open

$ dirp open [PATH]

OSの関連付けでファイルまたはディレクトリを開き、dirpは終了します。
Windowsなら既定アプリ、macOSならLaunch Services、Linuxならデスクトップ環境の
関連付けが利用されます。"#,
    },
    Topic {
        slug: "pick",
        title: "パスを取り出す",
        summary: "clipboard / pwd / realpath",
        body: r#"# pick

「対象を選ぶ」と「パスを外へ渡す」を一つにしたコマンドです。

$ dirp pick
  現在のディレクトリから1件選び、絶対パスをコピーします。

$ dirp pick .
  現在のディレクトリ自身の絶対パスをコピーします。

$ dirp pick hoge.txt
  hoge.txtの絶対パスをコピーします。

$ dirp pick src/
  srcディレクトリ自身の絶対パスをコピーします。

## 出力先

$ dirp pick README.md --to clipboard
  既定動作です。クリップボードへコピーします。

$ dirp pick README.md --to stdout
  スクリプト、パイプ、コマンド置換へ渡します。

stdoutモードでは、選択したパス以外をstdoutへ出しません。

## パスの表現

$ dirp pick README.md --format absolute
  既定動作です。絶対パスにします。

$ dirp pick README.md --format relative
  現在のディレクトリからの相対パスにします。

$ dirp pick . --format relative --to stdout
  「.」を出力します。

## symlinkとjunction

$ dirp pick link
  普段見ているパス表現を維持します。

$ dirp pick link --real
  symlinkやjunctionを解決した実体のパスにします。

SSH先では、OSクリップボードが手元のPCと異なる点に注意してください。
その場合は --to stdout が確実です。"#,
    },
    Topic {
        slug: "recipes",
        title: "レシピ",
        summary: "そのまま貼って使う例",
        body: r#"# PowerShell

選んだディレクトリへ移動:

$ function dcd {
$   $path = dirp pick --to stdout
$   if ($LASTEXITCODE -eq 0 -and $path) {
$     Set-Location -LiteralPath $path
$   }
$ }

相対パスを変数へ保存:

$ $file = dirp pick --format relative --to stdout

現在位置をクリップボードへコピー:

$ dirp pick .

## Bash / Zsh

選んだディレクトリへ移動:

$ dcd() {
$   local path
$   path="$(dirp pick --to stdout)" && cd -- "$path"
$ }

選んだファイルを別コマンドへ渡す:

$ tool "$(dirp pick --to stdout)"

## よく使う流れ

$ dirp
$ dirp view

一覧で状況を把握してから、名前を覚えずにファイルを選択します。

$ dirp edit --in src

対象ディレクトリが分かっているときは、最初からpickerを絞ります。

$ dirp pick Cargo.toml --format relative --to stdout

人間向けのクリップボードと、スクリプト向けstdoutを使い分けます。"#,
    },
    Topic {
        slug: "environment",
        title: "環境と設定",
        summary: "EDITOR / PAGER / NO_COLOR",
        body: r#"# 環境変数

VISUAL
  dirp editが最初に確認するエディタです。

EDITOR
  VISUALが未設定の場合に使用します。

PAGER
  dirp viewで使用するpagerと引数です。

NO_COLOR
  値に関係なく、設定されていれば一覧表示の色を無効にします。

## 設定例

PowerShell:

$ $env:VISUAL = "code --wait"
$ $env:PAGER = "less -R"
$ $env:NO_COLOR = "1"

Bash / Zsh:

$ export VISUAL="nvim"
$ export PAGER="less -R"
$ export NO_COLOR=1

## OS別のフォールバック

Windows
  editorはnotepad.exe、pagerはmore.comです。

Unix系
  editorはvi、pagerはless -RFXです。

エディタやpagerのコマンドに引数を含められます。
Visual Studio Codeを待機させたい場合は code --wait のように設定してください。

現時点では設定ファイルを読みません。動作はCLI引数と環境変数で完結します。"#,
    },
    Topic {
        slug: "troubleshooting",
        title: "困ったとき",
        summary: "エラーとTUIのキー一覧",
        body: r#"# help TUIの操作

← / → または Tab / Shift+Tab
  前後の章へ移動します。

↑ / ↓ または j / k
  本文を一行ずつスクロールします。

PageUp / PageDown
  本文を一画面ずつスクロールします。

Home / g
  章の先頭へ戻ります。

End / G
  章の末尾へ移動します。

1〜9
  対応する章へ直接移動します。

q / Esc / Ctrl+C
  helpを閉じます。

## TUIを使わず読む

$ dirp help --plain
$ dirp help pick --plain

リダイレクトやパイプ中も自動的にplain表示になります。

## clipboard is unavailable

デスクトップセッションのないLinuxやSSH先では、OSクリップボードを
利用できないことがあります。--to stdoutを使用してください。

## pager / editorを開始できない

PAGER、VISUAL、EDITORが実在するコマンドか確認してください。
一時的に --pager never を指定すると、pagerを使わず表示できます。

## pickerを開けない

pickerは対話端末を必要とします。自動処理ではPATHを明示してください。

## binary file

dirp viewはbinaryらしいファイルを端末へ出しません。
dirp open PATHで関連付けされたアプリを使用してください。"#,
    },
];

pub fn show(args: HelpArgs) -> Result<()> {
    let selected = args.topic.map(topic_index).unwrap_or(0);
    if args.plain || !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        print_plain(args.topic);
        return Ok(());
    }

    let mut terminal = ratatui::try_init().context("could not initialize help TUI")?;
    let result = HelpApp::new(selected).run(&mut terminal);
    let restore = ratatui::try_restore();

    result.context("help TUI failed")?;
    restore.context("could not restore terminal after help")
}

fn print_plain(topic: Option<HelpTopic>) {
    match topic {
        Some(topic) => print_topic(&TOPICS[topic_index(topic)]),
        None => {
            println!("DIRP HELP — 忘れても大丈夫。helpが覚えています。");
            for (index, topic) in TOPICS.iter().enumerate() {
                println!();
                println!("{}. {} — {}", index + 1, topic.title, topic.summary);
                println!("{}", "─".repeat(72));
                println!("{}", topic.body);
            }
        }
    }
}

fn print_topic(topic: &Topic) {
    println!("DIRP HELP / {} ({})", topic.title, topic.slug);
    println!("{}", "─".repeat(72));
    println!("{}", topic.body);
}

struct HelpApp {
    selected: usize,
    scroll: u16,
    max_scroll: u16,
    page_size: u16,
}

impl HelpApp {
    fn new(selected: usize) -> Self {
        Self {
            selected,
            scroll: 0,
            max_scroll: 0,
            page_size: 1,
        }
    }

    fn run(&mut self, terminal: &mut ratatui::DefaultTerminal) -> io::Result<()> {
        loop {
            terminal.draw(|frame| self.render(frame))?;

            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press && self.handle_key(key) => {
                    return Ok(());
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c')) {
            return true;
        }

        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return true,
            KeyCode::Left | KeyCode::BackTab => self.previous_topic(),
            KeyCode::Right | KeyCode::Tab => self.next_topic(),
            KeyCode::Up | KeyCode::Char('k') => {
                self.scroll = self.scroll.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.scroll = self.scroll.saturating_add(1).min(self.max_scroll);
            }
            KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_sub(self.page_size);
            }
            KeyCode::PageDown | KeyCode::Char(' ') => {
                self.scroll = self
                    .scroll
                    .saturating_add(self.page_size)
                    .min(self.max_scroll);
            }
            KeyCode::Home | KeyCode::Char('g') => self.scroll = 0,
            KeyCode::End | KeyCode::Char('G') => self.scroll = self.max_scroll,
            KeyCode::Char(character @ '1'..='9') => {
                self.selected = character as usize - '1' as usize;
                self.scroll = 0;
            }
            _ => {}
        }
        false
    }

    fn previous_topic(&mut self) {
        self.selected = if self.selected == 0 {
            TOPICS.len() - 1
        } else {
            self.selected - 1
        };
        self.scroll = 0;
    }

    fn next_topic(&mut self) {
        self.selected = (self.selected + 1) % TOPICS.len();
        self.scroll = 0;
    }

    fn render(&mut self, frame: &mut Frame<'_>) {
        let area = frame.area();
        frame.render_widget(
            Block::new().style(Style::default().bg(Color::Rgb(8, 12, 20))),
            area,
        );

        if area.width < 40 || area.height < 12 {
            self.render_too_small(frame, area);
            return;
        }

        let vertical = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(2),
        ])
        .split(area);
        self.render_header(frame, vertical[0]);

        if area.width >= 78 {
            let horizontal = Layout::horizontal([Constraint::Length(28), Constraint::Min(30)])
                .spacing(1)
                .split(vertical[1]);
            self.render_topics(frame, horizontal[0]);
            self.render_content(frame, horizontal[1]);
        } else {
            self.render_content(frame, vertical[1]);
        }

        self.render_footer(frame, vertical[2]);
    }

    fn render_header(&self, frame: &mut Frame<'_>, area: Rect) {
        let topic = &TOPICS[self.selected];
        let title = Line::from(vec![
            Span::styled(
                " DIRP HELP ",
                Style::default().fg(Color::Black).bg(ACCENT).bold(),
            ),
            Span::raw("  "),
            Span::styled(
                "忘れても大丈夫。helpが覚えています。",
                Style::default().fg(Color::Gray),
            ),
        ]);
        let location = Line::from(vec![
            Span::styled(
                format!(" {} / {} ", self.selected + 1, TOPICS.len()),
                Style::default().fg(EMPHASIS).bold(),
            ),
            Span::styled(topic.title, Style::default().fg(Color::White).bold()),
            Span::styled(
                format!("  {}", topic.summary),
                Style::default().fg(Color::DarkGray),
            ),
        ]);
        frame.render_widget(Paragraph::new(vec![title, location]), area);
    }

    fn render_topics(&self, frame: &mut Frame<'_>, area: Rect) {
        let items: Vec<ListItem<'_>> = TOPICS
            .iter()
            .enumerate()
            .map(|(index, topic)| {
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!("{} ", index + 1),
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::raw(topic.title),
                ]))
            })
            .collect();
        let list = List::new(items)
            .block(
                Block::new()
                    .title(" 章 ")
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::DarkGray))
                    .padding(Padding::vertical(1)),
            )
            .highlight_style(Style::default().fg(Color::Black).bg(ACCENT).bold())
            .highlight_symbol("▸ ");
        let mut state = ListState::default().with_selected(Some(self.selected));
        frame.render_stateful_widget(list, area, &mut state);
    }

    fn render_content(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let topic = &TOPICS[self.selected];
        let inner_width = area.width.saturating_sub(4).max(1) as usize;
        let inner_height = area.height.saturating_sub(2).max(1);
        self.page_size = inner_height.saturating_sub(1).max(1);
        self.max_scroll = wrapped_line_count(topic.body, inner_width)
            .saturating_sub(inner_height as usize)
            .min(u16::MAX as usize) as u16;
        self.scroll = self.scroll.min(self.max_scroll);

        let paragraph = Paragraph::new(styled_body(topic.body))
            .block(
                Block::new()
                    .title(format!(" {} ", topic.title))
                    .title_style(Style::default().fg(ACCENT).bold())
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::DarkGray))
                    .padding(Padding::horizontal(1)),
            )
            .wrap(Wrap { trim: false })
            .scroll((self.scroll, 0));
        frame.render_widget(paragraph, area);

        if self.max_scroll > 0 {
            let percent = self.scroll as f64 / self.max_scroll as f64;
            let marker_y =
                area.y + 1 + ((area.height.saturating_sub(3) as f64 * percent).round() as u16);
            if marker_y < area.bottom().saturating_sub(1) {
                frame.render_widget(
                    Paragraph::new("█")
                        .style(Style::default().fg(ACCENT))
                        .alignment(Alignment::Right),
                    Rect::new(area.right().saturating_sub(1), marker_y, 1, 1),
                );
            }
        }
    }

    fn render_footer(&self, frame: &mut Frame<'_>, area: Rect) {
        let line = Line::from(vec![
            key("←→/Tab"),
            Span::raw(" 章  "),
            key("↑↓/jk"),
            Span::raw(" scroll  "),
            key("PgUp/PgDn"),
            Span::raw(" page  "),
            key("1-9"),
            Span::raw(" jump  "),
            key("q/Esc"),
            Span::raw(" close"),
        ])
        .centered();
        frame.render_widget(Paragraph::new(line), area);
    }

    fn render_too_small(&self, frame: &mut Frame<'_>, area: Rect) {
        let text = Text::from(vec![
            Line::from("DIRP HELP").style(Style::default().fg(ACCENT).bold()),
            Line::from(""),
            Line::from("端末を 40×12 以上に広げてください。"),
            Line::from("q / Esc で閉じます。").style(Style::default().fg(Color::DarkGray)),
        ]);
        frame.render_widget(
            Paragraph::new(text)
                .alignment(Alignment::Center)
                .block(Block::bordered().border_type(BorderType::Rounded)),
            area,
        );
    }
}

fn key(label: &'static str) -> Span<'static> {
    Span::styled(
        format!(" {label} "),
        Style::default().fg(Color::Black).bg(Color::DarkGray),
    )
}

fn styled_body(body: &'static str) -> Text<'static> {
    let lines = body.lines().map(|line| {
        if let Some(heading) = line.strip_prefix("# ") {
            Line::from(heading).style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        } else if let Some(heading) = line.strip_prefix("## ") {
            Line::from(heading).style(Style::default().fg(EMPHASIS).add_modifier(Modifier::BOLD))
        } else if let Some(command) = line.strip_prefix("$ ") {
            Line::from(vec![
                Span::styled("$ ", Style::default().fg(Color::DarkGray)),
                Span::styled(command, Style::default().fg(COMMAND)),
            ])
        } else if line.ends_with(':') {
            Line::from(line).style(Style::default().fg(Color::LightBlue).bold())
        } else {
            Line::from(line)
        }
    });
    Text::from_iter(lines)
}

fn wrapped_line_count(body: &str, width: usize) -> usize {
    body.lines()
        .map(|line| {
            let visible = line
                .strip_prefix("# ")
                .or_else(|| line.strip_prefix("## "))
                .or_else(|| line.strip_prefix("$ "))
                .unwrap_or(line);
            UnicodeWidthStr::width(visible)
                .max(1)
                .div_ceil(width.max(1))
        })
        .sum()
}

fn topic_index(topic: HelpTopic) -> usize {
    match topic {
        HelpTopic::Quick => 0,
        HelpTopic::Listing => 1,
        HelpTopic::Choosing => 2,
        HelpTopic::Marks => 3,
        HelpTopic::Actions => 4,
        HelpTopic::Pick => 5,
        HelpTopic::Recipes => 6,
        HelpTopic::Environment => 7,
        HelpTopic::Troubleshooting => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn every_topic_has_a_unique_slug_and_content() {
        for (index, topic) in TOPICS.iter().enumerate() {
            assert!(!topic.body.trim().is_empty());
            assert!(
                TOPICS[..index]
                    .iter()
                    .all(|previous| previous.slug != topic.slug)
            );
        }
    }

    #[test]
    fn topic_enum_maps_to_expected_sections() {
        assert_eq!(TOPICS[topic_index(HelpTopic::Quick)].slug, "quick");
        assert_eq!(TOPICS[topic_index(HelpTopic::Pick)].slug, "pick");
        assert_eq!(
            TOPICS[topic_index(HelpTopic::Troubleshooting)].slug,
            "troubleshooting"
        );
    }

    #[test]
    fn wrapped_count_accounts_for_wide_characters() {
        assert_eq!(wrapped_line_count("日本語", 4), 2);
        assert_eq!(wrapped_line_count("abc\ndef", 20), 2);
    }

    #[test]
    fn number_keys_jump_to_topics() {
        let mut app = HelpApp::new(0);
        assert!(!app.handle_key(KeyEvent::new(KeyCode::Char('5'), KeyModifiers::NONE)));
        assert_eq!(app.selected, 4);
    }

    #[test]
    fn wide_tui_renders_navigation_and_content() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = HelpApp::new(0);

        terminal.draw(|frame| app.render(frame)).unwrap();

        let cells = &terminal.backend().buffer().content;
        let rendered: String = cells.iter().map(|cell| cell.symbol()).collect();
        assert!(rendered.contains("DIRP HELP"));
        assert!(cells.iter().any(|cell| cell.symbol() == "ま"));
        assert!(rendered.contains("dirp"));
    }
}
