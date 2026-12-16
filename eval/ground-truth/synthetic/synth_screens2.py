"""Second batch of synthetic Japanese screens (meetings, test recordings, customer documents).
All people, companies, addresses, numbers and keys are invented; phone numbers contain 0000,
keys are documented examples or random strings that are not valid credentials."""
from synth_common import page, ic, av
from synth_screens import SCREENS, screen

C = ['#2563eb', '#db2777', '#16a34a', '#ea580c', '#7c3aed', '#0891b2', '#ca8a04', '#64748b']

def tbl(head, rows, style=''):
    h = ''.join(f'<th>{x}</th>' for x in head)
    r = ''.join('<tr>' + ''.join(f'<td>{c}</td>' for c in row) + '</tr>' for row in rows)
    return f'<table style="{style}"><tr>{h}</tr>{r}</table>'

def card(inner, pad=16):
    return f'<div style="background:#fff;border:1px solid #e4e7eb;border-radius:10px;padding:{pad}px">{inner}</div>'

def kv(rows):
    return '<table>' + ''.join(f'<tr><td style="color:#64748b;width:150px">{k}</td><td>{v}</td></tr>' for k, v in rows) + '</table>'

@screen('spreadsheet-customers', 1600, 900)
def _():
    cols = 'ABCDEFGHI'
    data = [['顧客番号', '会社名', '担当者', '部署', '電話番号', 'メール', '郵便番号', '住所', '最終取引日'],
            ['C-10021', '有限会社みどり園芸', '松井 和也', '営業部', '052-000-1187', 'matsui@midori-engei.example.com', '460-0008', '愛知県名古屋市中区栄4-2-29', '2026/11/28'],
            ['C-10022', '株式会社北斗精機', '片山 恵美', '購買課', '011-000-3360', 'e.katayama@hokuto-seiki.example.com', '060-0807', '北海道札幌市北区北7条西2-8-1', '2026/11/30'],
            ['C-10025', '丸三フーズ株式会社', '野口 智也', '品質管理室', '06-0000-7741', 'noguchi.t@marusan-foods.example.com', '541-0041', '大阪府大阪市中央区北浜2-6-11', '2026/12/01'],
            ['C-10031', '合同会社ソラノ', '菅原 葵', '代表', '092-000-5524', 'aoi@sorano.example.com', '810-0001', '福岡県福岡市中央区天神2-11-3', '2026/12/02'],
            ['C-10033', '株式会社いろは出版', '堀 健一郎', '編集部', '03-0000-6219', 'hori@iroha-pub.example.com', '101-0051', '東京都千代田区神田神保町1-32', '2026/12/03'],
            ['C-10040', '東和建設株式会社', '村田 早紀', '総務部', '022-000-8452', 's.murata@towa-kensetsu.example.com', '980-0811', '宮城県仙台市青葉区一番町3-1-1', '2026/12/04'],
            ['C-10041', '株式会社ハルカ医療', '酒井 隼人', '情報システム課', '045-000-2908', 'h.sakai@haruka-med.example.com', '220-0012', '神奈川県横浜市西区みなとみらい2-3-5', '2026/12/05'],
            ['C-10047', '信州りんご農園', '宮崎 文子', '', '026-000-7713', 'info@shinshu-ringo.example.com', '380-0836', '長野県長野市南県町1082', '2026/12/06']]
    w = [90, 200, 110, 120, 130, 290, 90, 300, 110]
    head = '<tr><td style="background:#f3f3f3;width:40px"></td>' + ''.join(f'<td style="background:#f3f3f3;text-align:center;width:{w[i]}px">{c}</td>' for i, c in enumerate(cols)) + '</tr>'
    rows = ''.join(f'<tr><td style="background:#f3f3f3;text-align:center">{r + 1}</td>' + ''.join(f'<td style="{"font-weight:700;background:#e8f0fe" if r == 0 else ""}{";outline:2px solid #1a73e8" if (r, i) == (3, 2) else ""}">{v}</td>' for i, v in enumerate(row)) + '</tr>' for r, row in enumerate(data))
    rows += ''.join(f'<tr><td style="background:#f3f3f3;text-align:center">{r}</td>' + '<td></td>' * 9 + '</tr>' for r in range(10, 22))
    tools = ''.join(ic(i, 18, '#444') for i in ['refresh', 'print', 'filter', 'down', 'plus', 'chart', 'search'])
    body = f'''<div style="height:100vh;display:flex;flex-direction:column;background:#fff"><div style="display:flex;gap:10px;align-items:center;padding:8px 14px">{ic('doc',26,'#0f9d58')}<div><b>顧客リスト_2026下期.xlsx</b><div style="font-size:12px;color:#555">ファイル 編集 表示 挿入 表示形式 データ ツール</div></div><span style="flex:1"></span>{av('野', '#0f9d58')}<span class="btn pri" style="background:#c2e7ff;color:#001d35;border:0">{ic('lock',14)}共有</span></div>
<div style="display:flex;gap:14px;padding:6px 14px;border-top:1px solid #ddd;border-bottom:1px solid #ddd;background:#f8fafd">{tools}<span style="color:#555">100%</span><span>BIZ UDPゴシック</span><span>11</span></div>
<div style="display:flex;gap:8px;padding:4px 14px;border-bottom:1px solid #ddd;font-size:13px"><span style="width:60px;color:#555">C4</span><span>野口 智也</span></div>
<table style="font-size:13px;table-layout:fixed;border-collapse:collapse" class="g">{head}{rows}</table>
<div style="margin-top:auto;display:flex;gap:4px;padding:6px 14px;background:#f1f3f4"><span class="btn">{ic('plus',14)}</span><span class="btn" style="background:#e8f0fe">取引先一覧</span><span class="btn">請求先</span><span class="btn">メモ</span></div></div>'''
    return page(body, '.g td{border:1px solid #e2e2e2;padding:3px 6px;height:24px;overflow:hidden;white-space:nowrap}', "'BIZ UDPGothic'")

@screen('meeting-share', 1920, 1080)
def _():
    people = [('高', '高田 雅人'), ('宮', '宮本 さくら'), ('西', '西川 陽介'), ('藤', '藤井 理沙'), ('小', '小野 拓真')]
    tiles = ''.join(f'<div style="background:#2b2b2b;border-radius:8px;height:120px;display:grid;place-items:center;position:relative">{av(a, C[i])}<span style="position:absolute;left:8px;bottom:6px;font-size:12px;color:#fff">{n}{" (外部)" if i == 3 else ""}</span>{ic("x",14,"#f87171") if i == 2 else ""}</div>' for i, (a, n) in enumerate(people))
    shared = f'''<div style="background:#fff;color:#1f2933;border-radius:6px;padding:22px 28px;height:100%"><div style="display:flex;gap:10px;align-items:center;color:#64748b;font-size:13px">{ic('lock',14)} https://admin.shop.example.com/members/100285/edit</div>
<h2 style="margin:12px 0">会員情報の編集</h2>{kv([('会員ID', '100285'), ('氏名', '近藤 悠斗'), ('フリガナ', 'コンドウ ユウト'), ('メールアドレス', 'yuto.kondo@example.net'), ('電話番号', '080-0000-2715'), ('住所', '〒530-0001 大阪府大阪市北区梅田1-3-1 大阪駅前第1ビル7F'), ('生年月日', '1993年12月1日'), ('ポイント', '12,480 pt'), ('メモ', '12/3 電話にて住所変更の依頼あり。本人確認済み（免許証番号末尾 4471）')])}
<div style="margin-top:16px;display:flex;gap:10px"><span class="btn pri">保存</span><span class="btn">キャンセル</span></div></div>'''
    chat = ''.join(f'<div style="padding:6px 0"><b style="color:#93c5fd">{n}</b> <span style="color:#9ca3af;font-size:12px">{t}</span><div>{m}</div></div>' for n, t, m in [('宮本 さくら', '10:02', 'この会員さんの住所、旧住所のままでした'), ('高田 雅人', '10:03', '修正お願いします。テスト用アカウントは test-admin / Admin#2026 で入れます'), ('西川 陽介', '10:05', '議事録はこちら https://wiki.corp.example/pages/viewpage.action?pageId=88213')])
    body = f'''<div style="height:100vh;background:#1c1c1c;color:#e5e7eb;display:flex;flex-direction:column"><div style="display:flex;gap:12px;align-items:center;padding:8px 16px;background:#111">{ic('shield',16,'#22c55e')}<b>週次定例：会員管理の改修</b><span style="color:#9ca3af">ミーティングID 834 0000 2291　パスコード 552019</span><span style="flex:1"></span><span class="badge" style="background:#dc2626;color:#fff">● 録画中</span>{ic('users',18,'#e5e7eb')} 6</div>
<div style="flex:1;display:flex;gap:12px;padding:12px;min-height:0"><div style="flex:1;display:flex;flex-direction:column;gap:6px"><div style="background:#16a34a;color:#fff;font-size:13px;padding:4px 10px;border-radius:4px;width:fit-content">宮本 さくら さんが画面を共有しています</div><div style="flex:1">{shared}</div></div>
<div style="width:330px;display:flex;flex-direction:column;gap:8px">{tiles}<div style="background:#262626;border-radius:8px;padding:10px;flex:1;font-size:13px"><b>チャット</b>{chat}</div></div></div>
<div style="display:flex;gap:26px;justify-content:center;padding:10px;background:#111">{''.join(f'<span style="display:flex;flex-direction:column;align-items:center;font-size:11px;gap:3px">{ic(i,22,"#e5e7eb")}{t}</span>' for i, t in [('phone', 'ミュート'), ('eye', 'ビデオ'), ('users', '参加者'), ('mail', 'チャット'), ('cloud', '共有'), ('star', 'リアクション'), ('more', '詳細')])}<span class="btn" style="background:#dc2626;color:#fff;border:0">退出</span></div></div>'''
    return page(body)

@screen('ticket-backlog', 1440, 900)
def _():
    comments = [('桑原 樹', '#0891b2', '2026/12/08 18:20', '本番で再現しました。会員ID 100302 の方からの問い合わせです（問い合わせ番号 INQ-2026-04481）。'),
                ('大西 早苗', '#db2777', '2026/12/09 09:41', 'ログを確認したところ、決済代行からのコールバックが 401 でした。接続キーは管理画面の「外部連携」にあります。'),
                ('桑原 樹', '#0891b2', '2026/12/09 11:05', '再現手順: 1) test.user+qa03@example.com / Passw0rd!qa でログイン 2) カートに3点 3) コンビニ払いを選択')]
    cm = ''.join(f'<div style="display:flex;gap:10px;padding:12px 0;border-bottom:1px solid #eee">{av(n[0], c)}<div><b>{n}</b> <span style="color:#94a3b8;font-size:12px">{t}</span><div style="margin-top:4px;line-height:1.7">{m}</div></div></div>' for n, c, t, m in comments)
    side = kv([('状態', '<span class="badge" style="background:#fde68a">処理中</span>'), ('担当者', '桑原 樹'), ('報告者', '大西 早苗'), ('優先度', '高'), ('マイルストーン', '2026-12 リリース'), ('期限日', '2026/12/12'), ('関連', 'SHOP-1187, SHOP-1203')])
    body = f'''<div style="display:flex;height:100vh;background:#f0f2f5"><div style="width:56px;background:#42ce9f;display:flex;flex-direction:column;align-items:center;gap:22px;padding-top:16px;color:#fff">{ic('home',22,'#fff')}{ic('doc',22,'#fff')}{ic('bug',22,'#fff')}{ic('git',22,'#fff')}{ic('chart',22,'#fff')}{ic('gear',22,'#fff')}</div>
<div style="flex:1;padding:18px 24px"><div style="color:#64748b">ECサイト改修（SHOP） / 課題</div><h2 style="margin:6px 0">SHOP-1219 コンビニ払いで注文完了メールが届かない</h2>
<div style="display:grid;grid-template-columns:1fr 320px;gap:16px">{card('<div style="line-height:1.8">12/8 以降、コンビニ払いを選んだ注文で完了メールが送信されていない。<br>影響件数は 37 件（ORD-20261208-004090 〜 ORD-20261209-000131）。<br>メール送信サーバー smtp.corp.example のログに 550 エラーあり。</div><h4 style="margin:16px 0 0">コメント</h4>' + cm)}{card(side)}</div></div></div>'''
    return page(body)

@screen('github-pr', 1440, 900)
def _():
    commits = [('a3f9c21', 'fix: 会員検索で全角スペースを正規化', 'okamoto-rena'), ('7d1e0b4', 'test: 結合テストのダミー会員を追加', 'kuwabara-itsuki'), ('e52c8aa', 'chore: .env.example を更新', 'okamoto-rena')]
    cl = ''.join(f'<div style="display:flex;gap:10px;align-items:center;padding:8px 12px;border-bottom:1px solid #d0d7de">{ic("git",16,"#57606a")}{av(u[0].upper(), "#57606a")}<span style="flex:1">{m}</span><code style="color:#0969da">{h}</code></div>' for h, m, u in commits)
    diff = '''<div style="font-family:'M PLUS 1 Code',monospace;font-size:13px;border:1px solid #d0d7de;border-radius:6px;overflow:hidden"><div style="background:#f6f8fa;padding:6px 10px">tests/fixtures/members.json</div>
<div style="background:#e6ffec;padding:2px 10px">+  {"id": "900001", "name": "結合 太郎", "email": "ketsugo.taro@example.com", "tel": "090-0000-0001"},</div>
<div style="background:#e6ffec;padding:2px 10px">+  {"id": "900002", "name": "試験 花子", "email": "shiken.hanako@example.com", "tel": "090-0000-0002"},</div>
<div style="background:#ffebe9;padding:2px 10px">-  "api_token": "tk_9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d"</div><div style="background:#e6ffec;padding:2px 10px">+  "api_token": "${TEST_API_TOKEN}"</div></div>'''
    body = f'''<div style="background:#fff;min-height:100vh;font-size:14px"><div style="background:#24292f;color:#fff;display:flex;gap:16px;align-items:center;padding:12px 24px">{ic('git',28,'#fff')}<span>aoba-dev / order-api</span><span style="flex:1"></span>{ic('search',18,'#fff')}{ic('plus',18,'#fff')}{ic('bell',18,'#fff')}{av('岡', '#16a34a')}</div>
<div style="padding:20px 40px"><h2 style="margin:0;font-weight:400">会員検索の全角スペース対応 <span style="color:#57606a">#412</span></h2><div style="margin:8px 0 16px;display:flex;gap:8px;align-items:center"><span class="badge" style="background:#1f883d;color:#fff">Open</span><b>okamoto-rena</b> wants to merge 3 commits into <code>main</code> from <code>fix/member-search-space</code></div>
<div style="display:grid;grid-template-columns:1fr 280px;gap:24px"><div>{card('<b>概要</b><p>会員検索で「青木　美穂」のように全角スペースを含む氏名がヒットしない問題を修正。<br>確認環境: https://stg-admin.corp.example （確認用アカウントは 1Password の「stg-admin」）</p>')}<div style="margin:16px 0;border:1px solid #d0d7de;border-radius:6px">{cl}</div>{diff}</div>
<div style="font-size:13px;color:#57606a;line-height:2">Reviewers<br>{av('桑', '#0891b2')} kuwabara-itsuki<br>{av('藤', '#ea580c')} fujita-ryo<br>Assignees<br>okamoto-rena<br>Labels<br><span class="badge" style="background:#d73a4a;color:#fff">bug</span> <span class="badge" style="background:#0075ca;color:#fff">会員管理</span></div></div></div></div>'''
    return page(body)

@screen('cloud-console', 1600, 900)
def _():
    rows = [['web-prd-01', 'i-0a1b2c3d4e5f60718', 't3.large', '実行中', 'ap-northeast-1a', '10.20.1.11', '54.250.0.31', 'sg-0f12ab34cd56ef789'],
            ['web-prd-02', 'i-0b2c3d4e5f6071829', 't3.large', '実行中', 'ap-northeast-1c', '10.20.2.12', '54.250.0.32', 'sg-0f12ab34cd56ef789'],
            ['batch-prd-01', 'i-0c3d4e5f607182930', 'c6i.xlarge', '実行中', 'ap-northeast-1a', '10.20.1.40', '—', 'sg-0a98bc76de54fa321'],
            ['bastion', 'i-0d4e5f60718293041', 't3.micro', '実行中', 'ap-northeast-1a', '10.20.0.5', '13.112.0.77', 'sg-0c11dd22ee33ff445'],
            ['stg-db-tunnel', 'i-0e5f6071829304152', 't3.small', '停止済み', 'ap-northeast-1c', '10.30.2.8', '—', 'sg-0c11dd22ee33ff445']]
    r = [[f'<input type="checkbox"{" checked" if i == 3 else ""}> {a}', f'<span style="color:#0972d3">{b}</span>', c, f'<span style="color:{"#037f0c" if d == "実行中" else "#5f6b7a"}">● {d}</span>', e, f, g, h] for i, (a, b, c, d, e, f, g, h) in enumerate(rows)]
    detail = kv([('インスタンスID', 'i-0d4e5f60718293041 (bastion)'), ('パブリックIPv4', '13.112.0.77'), ('プライベートIPv4 DNS', 'ip-10-20-0-5.ap-northeast-1.compute.internal'), ('キーペア', 'aoba-bastion-2026'), ('IAMロール', 'arn:aws:iam::123456789012:role/bastion-ssm'), ('VPC ID', 'vpc-0123abcd4567ef890')])
    body = f'''<div style="height:100vh;background:#f2f3f3;font-size:13px"><div style="background:#232f3e;color:#fff;display:flex;gap:16px;align-items:center;padding:8px 18px">{ic('cloud',24,'#ff9900')}<span>サービス</span><span style="background:#fff;color:#555;border-radius:4px;padding:4px 10px;width:400px">{ic('search',14)} 検索</span><span style="flex:1"></span>{ic('bell',16,'#fff')}{ic('gear',16,'#fff')}<span>東京</span><span>aoba-prod-admin @ 1234-5678-9012</span></div>
<div style="padding:16px 22px"><h2 style="margin:0 0 10px;font-weight:600">インスタンス (5)</h2><div style="background:#fff;border:1px solid #e9ebed;border-radius:8px">{tbl(['名前', 'インスタンスID', 'タイプ', '状態', 'AZ', 'プライベートIP', 'パブリックIP', 'セキュリティグループ'], r)}</div>
<h3 style="margin:16px 0 8px">インスタンス: bastion</h3><div style="background:#fff;border:1px solid #e9ebed;border-radius:8px;padding:12px">{detail}</div></div></div>'''
    return page(body)

@screen('postman-api', 1440, 900)
def _():
    resp = '''{
  "order_id": "ORD-20261209-000142",
  "member": {
    "id": "100261",
    "name": "岡田 誠一郎",
    "email": "okada.s@example.jp",
    "tel": "075-000-1180"
  },
  "shipping_address": "京都府京都市上京区烏丸通下立売上る",
  "card_last4": "1881",
  "total": 24800,
  "created_at": "2026-12-09T10:21:09+09:00"
}'''
    hdr = [('Authorization', 'Bearer 5c2e8a1f9b7d3e6a0c4f8b2d7e1a9c3f'), ('X-Api-Key', 'ak_live_7Hq2Lr9Vx4Tz1Nm6Pb3Kd8Wf'), ('Content-Type', 'application/json'), ('X-Tenant-Id', 'tenant-aoba-0042')]
    h = ''.join(f'<tr><td><input type="checkbox" checked></td><td>{k}</td><td style="font-family:\'M PLUS 1 Code\',monospace">{v}</td></tr>' for k, v in hdr)
    body = f'''<div style="height:100vh;display:flex;background:#fff;font-size:13px"><div style="width:260px;border-right:1px solid #e5e5e5;padding:10px"><b>コレクション</b>{''.join(f'<div style="padding:6px 4px">{ic("folder",14)} {t}</div>' for t in ['注文API（本番）', '会員API（ステージング）', '配送連携', '決済コールバック'])}<div style="padding:6px 20px;background:#f2f2f2"><span style="color:#0cbb52;font-weight:700">GET</span> 注文詳細</div></div>
<div style="flex:1;display:flex;flex-direction:column"><div style="display:flex;gap:8px;padding:12px;border-bottom:1px solid #e5e5e5"><span class="btn" style="color:#0cbb52;font-weight:700">GET</span><div style="flex:1;border:1px solid #ccc;border-radius:4px;padding:6px 10px;font-family:'M PLUS 1 Code',monospace">https://api.shop.example.com/v2/orders/ORD-20261209-000142?include=member</div><span class="btn pri" style="background:#ff6c37;border-color:#ff6c37">送信</span></div>
<div style="padding:8px 12px;display:flex;gap:16px;color:#6b6b6b"><span>パラメータ</span><span>認可</span><b style="color:#000;border-bottom:2px solid #ff6c37">ヘッダー (4)</b><span>ボディ</span><span>テスト</span></div>
<div style="padding:0 12px">{tbl(['', 'キー', '値'], [], '')}<table>{h}</table></div>
<div style="padding:8px 12px;display:flex;gap:16px;border-top:1px solid #e5e5e5;margin-top:10px"><b>レスポンス</b><span style="color:#0cbb52">200 OK</span><span>128 ms</span><span>1.1 KB</span></div><pre style="margin:0 12px;padding:10px;background:#fafafa;border:1px solid #eee;font-family:'M PLUS 1 Code',monospace;font-size:13px">{resp}</pre></div></div>'''
    return page(body)

@screen('sql-client', 1440, 900)
def _():
    q = "SELECT member_id, name, email, tel, birth_date, card_token\n  FROM members\n WHERE rank = 'gold' AND last_login_at >= '2026-12-01'\n ORDER BY member_id;"
    rows = [['100248', '青木 美穂', 'miho.aoki@example.net', '090-0000-5128', '1988-04-12', 'tok_1QfA9bX2cD3eF4gH'], ['100285', '近藤 悠斗', 'yuto.kondo@example.net', '080-0000-2715', '1993-12-01', 'tok_1QfB8cY3dE4fG5hI'],
            ['100391', '佐野 まゆみ', 'mayumi.sano@example.org', '090-0000-6602', '1979-08-23', 'tok_1QfC7dZ4eF5gH6iJ'], ['100412', '杉本 亮介', 'r.sugimoto@example.com', '070-0000-9174', '1985-01-30', 'tok_1QfD6eA5fG6hI7jK'],
            ['100457', '田村 綾乃', 'ayano.tamura@example.jp', '080-0000-3381', '1999-10-09', 'tok_1QfE5fB6gH7iJ8kL']]
    body = f'''<div style="height:100vh;display:flex;flex-direction:column;background:#f5f5f5;font-size:13px"><div style="display:flex;gap:14px;padding:6px 12px;background:#e9e9e9">{''.join(ic(i, 18, '#333') for i in ['folder', 'doc', 'refresh', 'down', 'print', 'search', 'gear', 'bug'])}<span style="flex:1"></span><span>接続: prd-readonly@prd-db-replica.internal.corp.example:5432/shop</span></div>
<div style="display:flex;flex:1;min-height:0"><div style="width:240px;background:#fff;border-right:1px solid #ccc;padding:8px">{''.join(f'<div style="padding:3px {6 + 12 * d}px">{ic("folder" if d < 2 else "doc",14)} {t}</div>' for d, t in [(0, 'prd-db-replica'), (1, 'shop'), (2, 'members'), (2, 'orders'), (2, 'order_items'), (2, 'payments'), (2, 'shipments'), (1, 'audit')])}</div>
<div style="flex:1;display:flex;flex-direction:column"><pre style="margin:0;background:#fff;padding:10px 12px;font-family:'M PLUS 1 Code',monospace;font-size:14px;border-bottom:1px solid #ccc;height:120px">{q}</pre>
<div style="padding:6px 12px;color:#555">結果 1 — 5 行（0.024 秒）</div><div style="background:#fff;margin:0 12px;border:1px solid #ccc">{tbl(['member_id', 'name', 'email', 'tel', 'birth_date', 'card_token'], rows)}</div></div></div></div>'''
    return page(body, font="'BIZ UDPGothic'")

@screen('e2e-test-runner', 1600, 900)
def _():
    steps = [('✓', '会員ログイン', 'qa-user03@example.com / Qa!Pass2026', '1.2s'), ('✓', 'カートに商品を追加', 'SKU TEA-HJ-030 × 2', '0.8s'), ('✓', '配送先を入力', '山中 美咲 / 〒064-0809 北海道札幌市中央区南9条西4-3-15', '1.9s'),
             ('✓', 'クレジットカードで決済', '4000 0000 0000 0002 / 12/30 / 123', '2.4s'), ('✗', '注文完了メールを確認', 'expected: subject "ご注文ありがとうございます" ', '5.0s')]
    st = ''.join(f'<div style="display:flex;gap:10px;padding:8px 10px;border-bottom:1px solid #2d333b;{"background:#3a1d1d" if s == "✗" else ""}"><span style="color:{"#3fb950" if s == "✓" else "#f85149"}">{s}</span><div style="flex:1"><div>{t}</div><div style="color:#8b949e;font-size:12px">{d}</div></div><span style="color:#8b949e">{tm}</span></div>' for s, t, d, tm in steps)
    app = f'''<div style="background:#fff;color:#1f2933;height:100%;border-radius:6px;overflow:hidden"><div style="background:#f1f5f9;padding:6px 10px;font-size:12px;color:#64748b">https://stg-shop.corp.example/checkout/complete?order=ORD-20261216-000031</div>
<div style="padding:24px"><h2>{ic('check',24,'#16a34a')} ご注文ありがとうございました</h2><p>注文番号 <b>ORD-20261216-000031</b></p>{kv([('お名前', '山中 美咲 様'), ('お届け先', '〒064-0809 北海道札幌市中央区南9条西4-3-15'), ('電話番号', '011-000-4512'), ('お支払い', 'VISA 末尾 0002'), ('合計', '¥3,252')])}<p style="color:#64748b">ご登録のメールアドレス（qa-user03@example.com）に確認メールをお送りしました。</p></div></div>'''
    body = f'''<div style="height:100vh;display:flex;background:#0d1117;color:#c9d1d9;font-size:13px"><div style="width:520px;border-right:1px solid #30363d;display:flex;flex-direction:column"><div style="padding:10px;display:flex;gap:10px;align-items:center;border-bottom:1px solid #30363d">{ic('bug',18,'#58a6ff')}<b>checkout.spec.ts</b><span style="flex:1"></span><span style="color:#3fb950">4 passed</span><span style="color:#f85149">1 failed</span></div>{st}
<pre style="margin:10px;padding:10px;background:#161b22;border-radius:6px;white-space:pre-wrap;font-family:'M PLUS 1 Code',monospace;color:#f85149">Error: メールが見つかりません
  mailbox: http://mailhog.stg.corp.example:8025  user: qa-user03@example.com
  at tests/e2e/checkout.spec.ts:88:11</pre></div><div style="flex:1;padding:12px;display:flex;flex-direction:column;gap:8px"><div style="display:flex;gap:10px;color:#8b949e">{ic('refresh',16)}{ic('eye',16)}<span>Chromium 1280×720</span><span style="flex:1"></span><span>録画: videos/checkout-failed.webm</span></div><div style="flex:1">{app}</div></div></div>'''
    return page(body)

@screen('estimate-pdf', 1240, 1754)
def _():
    items = [('会員管理機能 改修（要件定義・設計）', '1', '式', '¥480,000'), ('同 実装・単体テスト', '1', '式', '¥920,000'), ('結合テスト・受入支援', '1', '式', '¥360,000'), ('保守（月額、3か月分）', '3', '月', '¥240,000')]
    tr = ''.join(f'<tr><td>{a}</td><td style="text-align:right">{b}</td><td>{c}</td><td style="text-align:right">{d}</td></tr>' for a, b, c, d in items)
    body = f'''<div style="padding:90px 100px;font-family:'Zen Kaku Gothic New',sans-serif;font-size:17px;line-height:1.7"><div style="text-align:center;font-size:34px;letter-spacing:.4em;margin-bottom:36px">御見積書</div>
<div style="display:flex;justify-content:space-between"><div><div style="font-size:22px;border-bottom:2px solid #333">株式会社ミナトロジスティクス　御中</div><div>情報システム部　西村 孝 様</div><div style="margin-top:20px">件名：会員管理システム改修</div><div>有効期限：2027年1月15日</div><div>納期：ご発注後 3か月</div></div>
<div style="text-align:right">見積番号　Q-2026-1187<br>発行日　2026年12月5日<br><br><b>株式会社アオバ開発</b><br>〒980-0021 宮城県仙台市青葉区中央2-9-27<br>TEL 022-000-3150　FAX 022-000-3151<br>営業二課　藤田 亮<br>r.fujita@aoba-dev.example.com</div></div>
<div style="margin-top:36px;font-size:26px;border-bottom:3px double #333;width:fit-content">お見積金額　¥2,200,000-（税込 ¥2,420,000）</div>
<table style="margin-top:36px;font-size:16px"><tr><th>項目</th><th style="text-align:right">数量</th><th>単位</th><th style="text-align:right">金額</th></tr>{tr}<tr><td></td><td></td><td>小計</td><td style="text-align:right">¥2,000,000</td></tr><tr><td></td><td></td><td>諸経費</td><td style="text-align:right">¥200,000</td></tr><tr><td></td><td></td><td>消費税</td><td style="text-align:right">¥220,000</td></tr></table>
<div style="margin-top:40px;border:1px solid #999;padding:16px 20px">備考<br>・前提：既存会員データ 128,400 件の移行を含みます。<br>・本番環境（prd-db-primary）への作業は貴社立会いのもと実施します。<br>・担当窓口：西村様（080-0000-1923）</div></div>'''
    return page(body)

@screen('delivery-slip', 1240, 900)
def _():
    body = f'''<div style="padding:40px;font-family:'BIZ UDPGothic',sans-serif;background:#fff"><div style="border:3px solid #15803d;border-radius:8px;display:grid;grid-template-columns:1fr 1fr;font-size:16px">
<div style="padding:16px;border-right:2px solid #15803d;border-bottom:2px solid #15803d"><div style="color:#15803d;font-weight:700">お届け先</div><div style="font-size:15px">〒 602-0881</div><div style="font-size:20px">京都府京都市上京区烏丸通下立売上る<br>桜鶴円町 22-4 コーポ烏丸 205</div><div style="font-size:24px;margin-top:8px">岡田 誠一郎 様</div><div>電話 075-000-1180</div></div>
<div style="padding:16px;border-bottom:2px solid #15803d"><div style="color:#15803d;font-weight:700">お問い合わせ伝票番号</div><div style="font-size:30px;letter-spacing:.08em">4389-0012-8810</div><div style="height:70px;margin-top:10px;background:repeating-linear-gradient(90deg,#000 0 2px,#fff 2px 4px,#000 4px 7px,#fff 7px 9px,#000 9px 10px,#fff 10px 13px)"></div><div>お届け予定日 12月18日　時間帯 14-16時</div></div>
<div style="padding:16px;border-right:2px solid #15803d"><div style="color:#15803d;font-weight:700">ご依頼主</div><div>〒 150-0002 東京都渋谷区渋谷3-12-18</div><div style="font-size:18px">茶房こもれび オンラインショップ</div><div>電話 03-0000-4419</div><div>注文番号 ORD-20261215-000877</div></div>
<div style="padding:16px"><div style="color:#15803d;font-weight:700">品名</div><div>食品（ほうじ茶・湯呑み）</div><div style="margin-top:10px">{ic('box',22,'#15803d')} 60サイズ　{ic('x',18,'#b91c1c')} 天地無用　{ic('shield',18,'#15803d')} ワレモノ注意</div><div style="margin-top:10px;font-size:13px;color:#555">発送日 2026/12/16　発店コード 031-702</div></div></div></div>'''
    return page(body)

@screen('appointment-calendar', 1440, 900)
def _():
    hours = list(range(9, 19))
    appts = [(0, 10, 1, '田中 美香 様', 'カット＋カラー', '#fde68a'), (1, 9.5, 1.5, '鈴木 一郎 様', '縮毛矯正', '#bfdbfe'), (2, 11, 1, '中川 七海 様', 'カット', '#fbcfe8'), (0, 13, 2, '石田 結衣 様（初回）', 'パーマ', '#bbf7d0'),
             (1, 14, 1, '森 健太郎 様', 'カット', '#fde68a'), (2, 15, 1.5, '原田 千夏 様', 'トリートメント', '#ddd6fe'), (3, 10, 1, '吉川 優 様', 'カット', '#fecaca'), (3, 16, 1, '小松 由香里 様', 'カラー', '#bfdbfe')]
    staff = ['山崎（店長）', '佐藤', '高木', '見習い 中村']
    grid = ''.join(f'<div style="position:absolute;left:70px;right:0;top:{40 + (h - 9) * 70}px;border-top:1px solid #e5e7eb"></div><div style="position:absolute;left:8px;top:{32 + (h - 9) * 70}px;color:#94a3b8;font-size:12px">{h}:00</div>' for h in hours)
    ap = ''.join(f'<div style="position:absolute;left:calc(70px + {s} * (100% - 70px) / 4 + 4px);width:calc((100% - 70px) / 4 - 8px);top:{40 + (t - 9) * 70 + 2}px;height:{d * 70 - 4}px;background:{c};border-radius:6px;padding:6px 8px;font-size:13px"><b>{n}</b><div>{m}</div><div style="color:#475569;font-size:12px">{int(t)}:{"30" if t % 1 else "00"}〜</div></div>' for s, t, d, n, m, c in appts)
    hd = ''.join(f'<div style="flex:1;text-align:center;font-weight:700">{s}</div>' for s in staff)
    body = f'''<div style="display:flex;height:100vh;background:#fff"><div style="width:280px;border-right:1px solid #e5e7eb;padding:16px"><b style="font-size:18px">{ic('cal',20,'#db2777')} サロン予約管理</b><div style="margin-top:16px;color:#64748b">2026年12月16日（水）</div>
<div style="margin-top:20px">{card('<b>次の来店</b><div style="margin-top:6px">田中 美香 様</div><div style="color:#64748b">090-0000-3371</div><div style="color:#64748b">会員番号 S-004812</div><div style="margin-top:6px;font-size:12px">前回: 11/18 カラー 7N（アレルギー注意）</div>', 12)}</div></div>
<div style="flex:1;padding:12px 16px"><div style="display:flex;padding-left:70px;margin-bottom:6px">{hd}</div><div style="position:relative;height:760px">{grid}{ap}</div></div></div>'''
    return page(body, font="'Zen Kaku Gothic New'")

@screen('wiki-runbook', 1440, 900)
def _():
    body = f'''<div style="display:flex;height:100vh;background:#fff"><div style="width:260px;background:#f4f5f7;padding:14px;font-size:13px"><b>{ic('doc',18,'#0052cc')} 開発チーム Wiki</b>{''.join(f'<div style="padding:5px {6 + 12 * d}px;{"background:#e9f2ff;color:#0052cc" if "障害" in t else ""}">{t}</div>' for d, t in [(0, 'ホーム'), (0, '環境一覧'), (1, '本番'), (1, 'ステージング'), (0, '運用手順'), (1, '障害対応手順（決済）'), (1, 'リリース手順'), (0, '議事録')])}</div>
<div style="flex:1;padding:24px 40px;line-height:1.8"><div style="color:#6b778c;font-size:13px">運用手順 / 障害対応手順（決済）　最終更新: 大西 早苗（2026/12/09）</div><h1 style="margin:6px 0 14px;font-size:28px">障害対応手順（決済）</h1>
<h3>1. 連絡先</h3>{tbl(['役割', '氏名', '連絡先'], [['一次対応', '大西 早苗', '080-0000-6624 / s.onishi@aoba-dev.example.com'], ['二次対応', '藤田 亮', '090-0000-1450'], ['決済代行 窓口', 'ペイステーション 技術サポート', '0120-000-881（加盟店ID 3120045）']])}
<h3>2. 管理画面へのログイン</h3><p>URL: https://merchant.paystation.example/login<br>ID: aoba_admin　パスワード: <code style="background:#f4f5f7;padding:2px 6px">Ps#7mQ2xL9vR</code>（1Password に移行予定）</p>
<h3>3. コールバックの再送</h3><pre style="background:#f4f5f7;padding:12px;border-radius:4px;font-family:'M PLUS 1 Code',monospace;font-size:13px">curl -X POST https://api.paystation.example/v1/callbacks/resend \\
  -u "pk_merchant_3120045:sk_merchant_8Jd3Kf9Lq2Wx7Zp4" \\
  -d '{{"order_id":"ORD-20261208-004090"}}'</pre></div></div>'''
    return page(body)

@screen('totp-setup', 1280, 900)
def _():
    import random
    rnd = random.Random(7)
    cells = ''.join(f'<rect x="{x * 8}" y="{y * 8}" width="8" height="8" fill="#000"/>' for y in range(29) for x in range(29)
                    if (x < 7 and y < 7 and (x in (0, 6) or y in (0, 6) or (2 <= x <= 4 and 2 <= y <= 4))) or (x > 21 and y < 7 and (x in (22, 28) or y in (0, 6) or (24 <= x <= 26 and 2 <= y <= 4))) or (x < 7 and y > 21 and (x in (0, 6) or y in (22, 28) or (2 <= x <= 4 and 24 <= y <= 26))) or (not (x < 8 and y < 8) and not (x > 20 and y < 8) and not (x < 8 and y > 20) and rnd.random() < .45))
    qr = f'<svg width="232" height="232" viewBox="0 0 232 232" style="background:#fff">{cells}</svg>'
    body = f'''<div style="background:#f1f5f9;min-height:100vh;display:grid;place-items:center"><div style="background:#fff;border-radius:14px;padding:32px 40px;width:620px;box-shadow:0 2px 10px #0001"><div style="display:flex;gap:10px;align-items:center">{ic('shield',26,'#2563eb')}<h2 style="margin:0">2段階認証の設定</h2></div>
<p style="color:#475569">認証アプリで次の QR コードを読み取ってください。アカウント: <b>sasaki.misaki@corp.example.com</b></p><div style="display:flex;gap:24px;align-items:center">{qr}<div><div style="color:#64748b;font-size:13px">読み取れない場合は次のキーを入力</div><code style="font-size:18px;letter-spacing:.06em">JBSW Y3DP EHPK 3PXP</code><div style="margin-top:16px;color:#64748b;font-size:13px">バックアップコード</div><code style="line-height:1.8">4821-9930　7712-0458<br>3306-5219　9047-1182</code></div></div>
<div style="margin-top:20px">確認コード <span style="display:inline-block;border:1px solid #cbd5e1;border-radius:6px;padding:8px 14px;letter-spacing:.3em">482 913</span></div><div style="margin-top:20px;display:flex;gap:10px"><span class="btn pri">有効にする</span><span class="btn">キャンセル</span></div></div></div>'''
    return page(body)

@screen('line-chat-mobile', 430, 932)
def _():
    msgs = [('l', '今日の打ち上げ、19時に新宿東口でいい？'), ('r', 'OK！お店は「炉端 しんじゅく」で予約しといた。予約番号 R-58821'), ('l', 'ありがとう！幹事の連絡先これで合ってる？ 090-0000-8216'), ('r', '合ってる。あと立替のPayPay送ってね。ID は kenta_0412 です'), ('l', '了解。住所も念のため → 東京都新宿区新宿3-24-1 新宿ビル8F')]
    m = ''.join(f'<div style="display:flex;justify-content:{"flex-end" if s == "r" else "flex-start"};gap:6px;margin:10px 12px">{"" if s == "r" else av("美", "#16a34a")}<div style="max-width:72%;background:{"#8de055" if s == "r" else "#fff"};border-radius:16px;padding:8px 12px;font-size:15px">{t}</div></div>' for s, t in msgs)
    body = f'''<div style="background:#8cabd8;min-height:100vh;display:flex;flex-direction:column;font-size:16px"><div style="background:#273246;color:#fff;display:flex;justify-content:space-between;padding:10px 18px;font-weight:600"><span>21:08</span><span>{ic('wifi',16,'#fff')}</span></div>
<div style="background:#273246;color:#fff;display:flex;gap:12px;align-items:center;padding:8px 14px">‹<b style="flex:1">新井 美咲</b>{ic('search',20,'#fff')}{ic('phone',20,'#fff')}{ic('more',20,'#fff')}</div><div style="flex:1">{m}</div>
<div style="background:#fff;display:flex;gap:12px;align-items:center;padding:10px 12px">{ic('plus',22,'#555')}{ic('eye',22,'#555')}<div style="flex:1;background:#f1f1f1;border-radius:16px;padding:6px 12px;color:#999">Aa</div>{ic('smile',22,'#555')}</div></div>'''
    return page(body)

@screen('explorer-files', 1366, 768)
def _():
    files = [('見積書_ミナトロジスティクス_Q-2026-1187.pdf', '2026/12/05 18:02', 'PDF', '182 KB'), ('顧客リスト_2026下期.xlsx', '2026/12/06 09:41', 'Excel', '64 KB'), ('議事録_1209_西村様.docx', '2026/12/09 17:30', 'Word', '38 KB'),
             ('本人確認書類_近藤悠斗.jpg', '2026/12/03 11:12', 'JPG', '2.1 MB'), ('stg接続情報.txt', '2026/12/08 14:05', 'テキスト', '1 KB'), ('請求書_INV-2026-1209-07.pdf', '2026/12/09 10:42', 'PDF', '182 KB')]
    r = ''.join(f'<tr><td>{ic("doc",16,"#2563eb")} {a}</td><td>{b}</td><td>{c}</td><td style="text-align:right">{d}</td></tr>' for a, b, c, d in files)
    nav = ''.join(f'<div style="padding:4px 8px">{ic(i,16,"#555")} {t}</div>' for i, t in [('star', 'クイック アクセス'), ('folder', 'デスクトップ'), ('down', 'ダウンロード'), ('doc', 'ドキュメント'), ('cloud', 'OneDrive - アオバ開発'), ('box', 'PC'), ('wifi', 'ネットワーク')])
    body = f'''<div style="height:100vh;background:#fff;font-size:13px;display:flex;flex-direction:column"><div style="background:#f3f3f3;padding:8px 12px;display:flex;gap:10px;align-items:center">{ic('folder',16,'#e8a33d')} 営業資料<span style="flex:1"></span>—　□　{ic('x',14)}</div>
<div style="display:flex;gap:10px;align-items:center;padding:6px 12px;border-bottom:1px solid #e5e5e5">← → ↑ {ic('refresh',14)}<div style="flex:1;border:1px solid #ccc;padding:4px 8px">C:\\Users\\r.fujita\\OneDrive - アオバ開発\\営業資料\\2026下期</div><div style="width:240px;border:1px solid #ccc;padding:4px 8px;color:#999">{ic('search',14)} 2026下期の検索</div></div>
<div style="display:flex;gap:16px;padding:6px 12px;border-bottom:1px solid #e5e5e5">{''.join(f'<span>{ic(i,16)} {t}</span>' for i, t in [('plus', '新規作成'), ('clip', '切り取り'), ('doc', 'コピー'), ('trash', '削除'), ('filter', '並べ替え'), ('eye', '表示')])}</div>
<div style="display:flex;flex:1"><div style="width:220px;border-right:1px solid #e5e5e5;padding:8px">{nav}</div><div style="flex:1;padding:8px">{tbl(['名前', '更新日時', '種類', 'サイズ'], [], '')}<table>{r}</table></div></div><div style="padding:4px 12px;color:#555;border-top:1px solid #e5e5e5">6 個の項目</div></div>'''
    return page(body, font="'BIZ UDPGothic'")

@screen('kintone-apps', 1440, 900)
def _():
    apps = [('users', '顧客管理'), ('cart', '受注管理'), ('cal', '日報'), ('doc', '稟議'), ('yen', '経費精算'), ('truck', '配送状況'), ('bug', '不具合管理'), ('box', '在庫'), ('chart', '売上分析'), ('mail', '問い合わせ'), ('star', 'ナレッジ'), ('shield', '権限申請')]
    a = ''.join(f'<div style="background:#fff;border:1px solid #e3e7e8;border-radius:8px;padding:18px;display:flex;flex-direction:column;align-items:center;gap:10px"><span style="width:56px;height:56px;border-radius:12px;background:{C[i % 8]};display:grid;place-items:center">{ic(n,30,"#fff")}</span>{t}</div>' for i, (n, t) in enumerate(apps))
    body = f'''<div style="min-height:100vh;background:#f6f7f8"><div style="background:#fff;border-bottom:1px solid #e3e7e8;display:flex;gap:16px;align-items:center;padding:10px 20px">{ic('home',22,'#3498db')}<b>ポータル</b><span style="flex:1"></span>{ic('search')}{ic('bell')}{ic('gear')}{ic('more')}</div>
<div style="padding:24px 40px"><h3 style="margin:0 0 14px">アプリ</h3><div style="display:grid;grid-template-columns:repeat(6,1fr);gap:14px">{a}</div><h3 style="margin:26px 0 12px">お知らせ</h3>{card('年末年始の休業期間は 12/29〜1/3 です。期間中のシステム停止はありません。')}</div></div>'''
    return page(body)

@screen('bank-transfer', 1280, 900)
def _():
    body = f'''<div style="min-height:100vh;background:#f5f7fb"><div style="background:#0b3d91;color:#fff;display:flex;gap:16px;align-items:center;padding:12px 30px"><b style="font-size:18px">{ic('yen',22,'#fff')} みずなみ銀行 法人インターネットバンキング</b><span style="flex:1"></span><span>株式会社アオバ商事 様</span><span>前回ログイン 2026/12/15 18:42</span></div>
<div style="max-width:900px;margin:24px auto">{card('<h2 style="margin:0 0 12px">振込内容の確認</h2>' + kv([('支払元口座', '渋谷支店 普通 3012458 カ）アオバシヨウジ'), ('振込先', 'みずなみ銀行 渋谷支店 普通 1234567'), ('受取人名', 'カ）カスミデザイン'), ('振込金額', '¥305,800'), ('手数料', '¥440'), ('振込指定日', '2026年12月28日'), ('依頼人名', 'カ）アオバシヨウジ ケイリ サトウ'), ('EDI情報', 'INV-2026-1209-07')]) + '<div style="margin-top:16px">ワンタイムパスワード <span style="display:inline-block;border:1px solid #cbd5e1;border-radius:6px;padding:6px 14px;letter-spacing:.3em">●●●●●●</span></div><div style="margin-top:16px;display:flex;gap:10px"><span class="btn pri" style="background:#0b3d91">承認する</span><span class="btn">修正する</span></div>', 24)}</div></div>'''
    return page(body)

@screen('callcenter-crm', 1600, 900)
def _():
    hist = [('12/16 10:12', '着信', '配送日の変更依頼。12/18→12/20 に変更済み。'), ('12/02 15:40', '発信', '定期便の解約引き止め。継続で合意（担当 小池）。'), ('11/20 11:05', 'メール', 'クレジットカード期限切れの案内')]
    h = ''.join(f'<tr><td>{a}</td><td>{b}</td><td>{c}</td></tr>' for a, b, c in hist)
    body = f'''<div style="height:100vh;display:flex;flex-direction:column;background:#eef2f6;font-size:14px"><div style="background:#0f172a;color:#fff;display:flex;gap:16px;align-items:center;padding:8px 18px">{ic('phone',20,'#22c55e')}<b>通話中 03:42</b><span>着信番号 090-0000-3371</span><span style="flex:1"></span><span class="btn" style="background:#dc2626;color:#fff;border:0">終話</span><span class="btn" style="background:#334155;color:#fff;border:0">保留</span><span class="btn" style="background:#334155;color:#fff;border:0">転送</span><span>オペレーター 小池 まどか（内線 2214）</span></div>
<div style="display:grid;grid-template-columns:1fr 1fr;gap:16px;padding:16px">{card('<h3 style="margin:0 0 8px">顧客情報</h3>' + kv([('顧客番号', 'K-0091822'), ('氏名', '田中 美香（タナカ ミカ）'), ('生年月日', '1984/02/14'), ('住所', '〒214-0014 神奈川県川崎市多摩区登戸2763'), ('メール', 'mika.tanaka84@example.com'), ('契約', '定期便コース A（毎月 15 日）'), ('支払方法', 'クレジットカード ****-****-****-3021'), ('本人確認', '生年月日と郵便番号で確認済み')]))}
{card('<h3 style="margin:0 0 8px">対応履歴</h3>' + tbl(['日時', '種別', '内容'], []) + '<table>' + h + '</table><h3 style="margin:16px 0 8px">メモ</h3><div style="border:1px solid #cbd5e1;border-radius:6px;padding:10px;min-height:120px;background:#fff">12/20 着に変更。次回請求額 ¥4,980。お客様より「夜は 080-0000-5532（ご主人）へ」とのこと。</div>')}</div></div>'''
    return page(body)

@screen('outlook-calendar', 1600, 900)
def _():
    days = ['12/14 (月)', '12/15 (火)', '12/16 (水)', '12/17 (木)', '12/18 (金)']
    ev = [(0, 10, 1, '週次定例（会員管理）', 'Teams / 高田、宮本、西川'), (1, 13, 1.5, 'ミナトロジ様 打合せ', '港区港南2-16-4 8F 受付で西村様を呼出'), (2, 9.5, .5, '1on1 藤田', ''), (2, 15, 1, '面接：中途採用 B さん', '候補者 浅野 陽菜（エージェント経由）'),
          (3, 11, 1, 'ペイステーション 障害振り返り', 'ID 834 0000 2291 / パスコード 552019'), (4, 16, 2, '忘年会', '炉端 しんじゅく（予約番号 R-58821）')]
    grid = ''.join(f'<div style="position:absolute;left:60px;right:0;top:{(h - 9) * 64}px;border-top:1px solid #edebe9"></div><div style="position:absolute;left:6px;top:{(h - 9) * 64 - 8}px;color:#605e5c;font-size:12px">{h}:00</div>' for h in range(9, 20))
    e = ''.join(f'<div style="position:absolute;left:calc(60px + {d} * (100% - 60px) / 5 + 3px);width:calc((100% - 60px) / 5 - 6px);top:{(t - 9) * 64 + 2}px;height:{max(l * 64 - 4, 28)}px;background:#deecf9;border-left:4px solid #0078d4;padding:4px 8px;font-size:13px;overflow:hidden"><b>{a}</b><div style="color:#323130">{b}</div></div>' for d, t, l, a, b in ev)
    body = f'''<div style="height:100vh;display:flex;flex-direction:column;background:#fff;font-size:13px"><div style="background:#0078d4;color:#fff;display:flex;gap:14px;align-items:center;padding:8px 16px">{ic('cal',20,'#fff')}<b>予定表</b><span style="flex:1"></span><span style="background:#fff3;padding:4px 12px;border-radius:4px">{ic('search',14,'#fff')} 検索</span>{ic('bell',16,'#fff')}{av('佐', '#7c3aed')}</div>
<div style="display:flex;flex:1;min-height:0"><div style="width:230px;border-right:1px solid #edebe9;padding:12px"><span class="btn pri" style="background:#0078d4">{ic('plus',14,'#fff')} 新しいイベント</span><div style="margin-top:16px;line-height:2">マイ予定表<br>{ic('check',14)} 佐藤 健一<br>{ic('check',14)} 藤田 亮<br>{ic('check',14)} 会議室 7F-A</div></div>
<div style="flex:1;padding:8px 12px"><div style="display:flex;padding-left:60px">{''.join(f'<div style="flex:1;text-align:center;font-weight:600;{"color:#0078d4" if i == 2 else ""}">{d}</div>' for i, d in enumerate(days))}</div><div style="position:relative;height:720px;margin-top:10px">{grid}{e}</div></div></div></div>'''
    return page(body)

@screen('er-diagram', 1600, 900)
def _():
    ents = [(60, 80, 'members', ['member_id PK', 'name', 'email', 'tel', 'rank']), (460, 80, 'orders', ['order_id PK', 'member_id FK', 'total', 'status', 'created_at']), (860, 80, 'order_items', ['item_id PK', 'order_id FK', 'sku', 'qty']),
            (460, 420, 'payments', ['payment_id PK', 'order_id FK', 'method', 'amount']), (860, 420, 'shipments', ['shipment_id PK', 'order_id FK', 'carrier', 'tracking_no']), (1260, 80, 'products', ['sku PK', 'name', 'price'])]
    e = ''.join(f'<div style="position:absolute;left:{x}px;top:{y}px;width:260px;border:2px solid #334155;border-radius:6px;background:#fff"><div style="background:#334155;color:#fff;padding:6px 10px;font-weight:700">{ic("box",16,"#fff")} {n}</div>' + ''.join(f'<div style="padding:4px 10px;border-top:1px solid #e2e8f0;font-family:\'M PLUS 1 Code\',monospace;font-size:13px">{c}</div>' for c in cols) + '</div>' for x, y, n, cols in ents)
    lines = '<svg style="position:absolute;inset:0" width="1600" height="900"><g stroke="#64748b" stroke-width="2" fill="none"><path d="M320 140H460"/><path d="M720 140H860"/><path d="M590 300V420"/><path d="M720 180C800 180 800 480 860 480"/><path d="M1120 140H1260"/></g></svg>'
    body = f'''<div style="height:100vh;background:#f8fafc;background-image:radial-gradient(#cbd5e1 1px,transparent 1px);background-size:20px 20px;position:relative"><div style="position:absolute;top:16px;right:20px;display:flex;gap:10px">{''.join(f'<span class="btn">{ic(i,16)}</span>' for i in ['plus', 'search', 'down', 'print', 'gear'])}</div><div style="position:absolute;left:60px;top:20px;font-size:20px;font-weight:700">ショップDB 論理ER図 v3</div>{lines}{e}</div>'''
    return page(body)

@screen('signup-validation', 1280, 1000)
def _():
    f = [('メールアドレス', 'ryota.ishikawa@example.com', ''), ('パスワード', '●●●●●●●●●', '8文字以上で英数字を含めてください'), ('お名前', '石川 亮太', ''), ('電話番号', '090-0000-77', '電話番号の形式が正しくありません'), ('郵便番号', '060-0042', ''), ('住所', '北海道札幌市中央区大通西10-4 南大通ビル', ''), ('生年月日', '1991 年 7 月 3 日', '')]
    ERR = '<div style="color:#dc2626;font-size:13px;margin-top:4px">' + ic('x', 12, '#dc2626') + ' '
    rows = ''.join(f'<div style="padding:8px 0"><div style="font-weight:500">{l}</div><div style="border:1px solid {"#dc2626" if e else "#cbd5e1"};border-radius:6px;padding:10px 12px;margin-top:4px">{v}</div>{(ERR + e + '</div>') if e else ''}</div>' for l, v, e in f)
    body = f'''<div style="min-height:100vh;background:#fff7ed;display:grid;place-items:center;padding:30px"><div style="background:#fff;border-radius:14px;padding:30px 40px;width:620px;border:1px solid #fed7aa"><h2 style="margin:0 0 4px">{ic('users',22,'#ea580c')} 新規会員登録</h2><p style="color:#9a3412;margin:0 0 12px">入力内容にエラーがあります（2件）</p>{rows}<div style="margin-top:16px;display:flex;gap:10px"><span class="btn pri" style="background:#ea580c;border-color:#ea580c">登録する</span><span class="btn">戻る</span></div></div></div>'''
    return page(body)
