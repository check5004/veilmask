"""Synthetic Japanese business screens for the veilmask ground truth.
All people, companies, addresses, numbers and keys below are invented.
Secrets use documented example values or random strings that are not valid credentials."""
from synth_common import page, ic, av

SCREENS = []
def screen(name, w, h):
    def deco(f):
        SCREENS.append((name, w, h, f()))
        return f
    return deco

def admin_shell(active, content, title, brand='ショップ管理'):
    items = [('home', 'ダッシュボード'), ('cart', '注文管理'), ('box', '商品管理'), ('users', '会員管理'), ('truck', '配送'), ('yen', '売上・請求'), ('chart', 'レポート'), ('gear', '設定')]
    nav = ''.join(f'<a class="{"on" if l == active else ""}">{ic(i)}{l}</a>' for i, l in items)
    return f'''<div style="display:flex;height:100vh"><div class="side"><div style="display:flex;gap:8px;align-items:center;padding:6px 10px 16px;color:#fff;font-weight:700">{ic('cart', 22, '#60a5fa')}{brand}</div>{nav}</div>
<div style="flex:1;display:flex;flex-direction:column;background:#f5f7fa"><div class="top"><b style="font-size:17px">{title}</b><span style="flex:1"></span>{ic('search')}{ic('bell')}{av('佐', '#7c3aed')}<span>佐々木 美咲</span></div>
<div style="padding:18px;overflow:hidden">{content}</div></div></div>'''

@screen('ec-order-list', 1440, 900)
def _():
    rows = [
        ('ORD-20261208-004127', '2026/12/08 21:14', '高橋 健太', '東京都世田谷区桜新町2-14-7', '090-0000-3381', '¥12,980', ('未発送', '#fef3c7', '#92400e')),
        ('ORD-20261208-004126', '2026/12/08 20:51', '中村 さやか', '大阪府吹田市江坂町1-23-5 江坂ハイツ302', '080-0000-7124', '¥4,320', ('発送準備中', '#dbeafe', '#1e40af')),
        ('ORD-20261208-004125', '2026/12/08 19:02', '小林 大輔', '愛知県名古屋市中区栄3-8-12', '070-0000-5590', '¥28,600', ('発送済み', '#dcfce7', '#166534')),
        ('ORD-20261208-004124', '2026/12/08 17:45', '伊藤 由美子', '福岡県福岡市中央区天神4-6-8', '090-0000-2047', '¥7,150', ('発送済み', '#dcfce7', '#166534')),
        ('ORD-20261208-004123', '2026/12/08 16:30', '渡辺 翔', '北海道札幌市北区北7条西5-1-3', '080-0000-9836', '¥3,980', ('キャンセル', '#fee2e2', '#991b1b')),
        ('ORD-20261208-004122', '2026/12/08 15:08', '山本 恵', '神奈川県横浜市港北区日吉本町1-4-20', '090-0000-6612', '¥15,400', ('発送済み', '#dcfce7', '#166534')),
        ('ORD-20261208-004121', '2026/12/08 13:22', '加藤 隆之', '京都府京都市左京区下鴨松原町31', '070-0000-1458', '¥9,900', ('未発送', '#fef3c7', '#92400e')),
        ('ORD-20261208-004120', '2026/12/08 11:57', '吉田 真理子', '宮城県仙台市青葉区一番町2-2-11', '080-0000-3307', '¥21,780', ('発送済み', '#dcfce7', '#166534')),
        ('ORD-20261208-004119', '2026/12/08 10:03', '松本 拓海', '広島県広島市南区段原1-9-6', '090-0000-8851', '¥5,500', ('発送準備中', '#dbeafe', '#1e40af')),
    ]
    tr = ''.join(f'<tr><td><input type="checkbox"></td><td style="color:#2563eb">{o}</td><td>{d}</td><td>{n}</td><td>{a}</td><td>{p}</td><td style="text-align:right">{y}</td><td><span class="badge" style="background:{s[1]};color:{s[2]}">{s[0]}</span></td><td>{ic("more")}</td></tr>' for o, d, n, a, p, y, s in rows)
    c = f'''<div style="display:flex;gap:8px;margin-bottom:12px"><span class="btn">{ic('filter',14)}絞り込み</span><span class="btn">{ic('cal',14)}2026/12/08</span><span class="btn">{ic('down',14)}CSV出力</span><span style="flex:1"></span><span class="btn pri">{ic('truck',14,'#fff')}一括発送</span></div>
<div style="background:#fff;border:1px solid #e4e7eb;border-radius:8px"><table><tr><th></th><th>注文番号</th><th>注文日時</th><th>購入者</th><th>お届け先住所</th><th>電話番号</th><th>合計</th><th>状態</th><th></th></tr>{tr}</table></div>
<div style="margin-top:10px;color:#616e7c;font-size:12px">全 1,284 件中 1〜9 件を表示</div>'''
    return page(admin_shell('注文管理', c, '注文一覧'))

@screen('ec-order-detail', 1440, 900)
def _():
    c = f'''<div style="display:grid;grid-template-columns:1.3fr 1fr;gap:16px">
<div style="background:#fff;border:1px solid #e4e7eb;border-radius:8px;padding:16px"><div style="display:flex;justify-content:space-between"><b>注文番号 ORD-20261207-003958</b><span class="badge" style="background:#dbeafe;color:#1e40af">発送準備中</span></div>
<p style="color:#616e7c;margin:6px 0 14px">注文日時 2026年12月7日 22:41　決済 クレジットカード</p>
<table><tr><th>商品</th><th>SKU</th><th>数量</th><th style="text-align:right">小計</th></tr>
<tr><td>{ic('box')} 有機ほうじ茶 ティーバッグ 30包</td><td>TEA-HJ-030</td><td>2</td><td style="text-align:right">¥2,592</td></tr>
<tr><td>{ic('box')} 九谷焼 湯呑み 藍</td><td>CER-KT-112</td><td>1</td><td style="text-align:right">¥4,840</td></tr>
<tr><td>送料</td><td></td><td></td><td style="text-align:right">¥660</td></tr><tr><td><b>合計（税込）</b></td><td></td><td></td><td style="text-align:right"><b>¥8,092</b></td></tr></table>
<h4 style="margin:18px 0 6px">決済情報</h4><p style="margin:2px 0">VISA **** **** **** 4242　有効期限 08/29</p><p style="margin:2px 0">承認番号 A7731920　取引ID ch_3QfZ8aJx2Ko9LmPq0R1sT4uV</p></div>
<div style="display:flex;flex-direction:column;gap:16px"><div style="background:#fff;border:1px solid #e4e7eb;border-radius:8px;padding:16px">
<h4 style="margin:0 0 8px">{ic('users',16)} 購入者</h4><p style="margin:3px 0">森田 千尋（モリタ チヒロ）</p><p style="margin:3px 0">会員ID M-00482917</p><p style="margin:3px 0">{ic('mail',14)} chihiro.morita@example.com</p><p style="margin:3px 0">{ic('phone',14)} 090-0000-4471</p></div>
<div style="background:#fff;border:1px solid #e4e7eb;border-radius:8px;padding:16px"><h4 style="margin:0 0 8px">{ic('truck',16)} お届け先</h4>
<p style="margin:3px 0">〒231-0023</p><p style="margin:3px 0">神奈川県横浜市中区山下町25-1 ベイサイドコート1104</p><p style="margin:3px 0">森田 千尋 様</p><p style="margin:3px 0">配送希望 12/10 午前中　伝票番号 4389-0012-7765</p></div>
<div style="background:#fff;border:1px solid #e4e7eb;border-radius:8px;padding:16px"><h4 style="margin:0 0 8px">{ic('doc',16)} 社内メモ</h4><p style="margin:0">前回配送時に不在。お客様より携帯への連絡希望あり（担当: 佐々木）</p></div></div></div>'''
    return page(admin_shell('注文管理', c, '注文詳細'))

@screen('member-list', 1366, 768)
def _():
    rows = [('100248', '青木 美穂', 'アオキ ミホ', 'miho.aoki@example.net', '1988/04/12', '女性', 'ゴールド', '2019/06/03'),
            ('100249', '石井 拓也', 'イシイ タクヤ', 't.ishii1975@example.org', '1975/11/30', '男性', 'レギュラー', '2019/06/04'),
            ('100253', '上田 菜々子', 'ウエダ ナナコ', 'nanako_u@example.com', '1996/02/18', '女性', 'シルバー', '2019/06/11'),
            ('100261', '岡田 誠一郎', 'オカダ セイイチロウ', 'okada.s@example.jp', '1962/09/05', '男性', 'プラチナ', '2019/07/01'),
            ('100277', '木村 あかり', 'キムラ アカリ', 'akari.kimura@example.com', '2001/07/22', '女性', 'レギュラー', '2019/07/19'),
            ('100285', '近藤 悠斗', 'コンドウ ユウト', 'yuto.kondo@example.net', '1993/12/01', '男性', 'ゴールド', '2019/08/02'),
            ('100302', '斎藤 ひろみ', 'サイトウ ヒロミ', 'hiromi.saito@example.org', '1980/03/27', '女性', 'シルバー', '2019/08/26'),
            ('100318', '清水 浩二', 'シミズ コウジ', 'k.shimizu@example.com', '1970/06/14', '男性', 'レギュラー', '2019/09/09')]
    tr = ''.join(f'<tr><td>{a}</td><td>{b}<div style="font-size:11px;color:#9aa5b1">{c}</div></td><td>{d}</td><td>{e}</td><td>{f}</td><td>{g}</td><td>{h}</td><td>{ic("eye",16)} {ic("gear",16)}</td></tr>' for a, b, c, d, e, f, g, h in rows)
    c = f'''<div style="display:flex;gap:8px;margin-bottom:12px;align-items:center"><span class="btn" style="width:320px;color:#9aa5b1">{ic('search',14)}氏名・メール・会員IDで検索</span><span class="btn">{ic('filter',14)}ランク</span><span style="flex:1"></span><span class="btn pri">{ic('plus',14,'#fff')}会員を追加</span></div>
<div style="background:#fff;border:1px solid #e4e7eb;border-radius:8px"><table><tr><th>会員ID</th><th>氏名</th><th>メールアドレス</th><th>生年月日</th><th>性別</th><th>ランク</th><th>登録日</th><th></th></tr>{tr}</table></div>'''
    return page(admin_shell('会員管理', c, '会員一覧'), font="'BIZ UDPGothic'")

@screen('crm-customer', 1440, 900)
def _():
    hist = [('2026/12/05', '訪問', '見積書 Q-2026-1187 を提出。来期予算で検討とのこと。'), ('2026/11/20', '電話', '情報システム部 西村様より導入時期の相談。'), ('2026/11/02', 'メール', '資料送付（製品カタログ、導入事例）')]
    h = ''.join(f'<div style="display:flex;gap:12px;padding:10px 0;border-bottom:1px solid #eee">{ic("cal",16)}<div><b>{d}</b> <span class="badge" style="background:#eef2ff;color:#3730a3">{t}</span><div>{m}</div></div></div>' for d, t, m in hist)
    body = f'''<div style="display:flex;height:100vh;background:#f8fafc"><div style="width:64px;background:#0f766e;display:flex;flex-direction:column;align-items:center;gap:22px;padding-top:18px;color:#ccfbf1">{ic('home',22)}{ic('users',22)}{ic('cal',22)}{ic('mail',22)}{ic('chart',22)}{ic('gear',22)}</div>
<div style="flex:1;padding:20px 28px"><div style="color:#64748b">顧客 / 法人 / 詳細</div><h2 style="margin:6px 0 2px">株式会社ミナトロジスティクス</h2><div style="color:#64748b">取引先コード C-013374　業種 運輸・倉庫　ランク A</div>
<div style="display:grid;grid-template-columns:1fr 1fr;gap:18px;margin-top:16px"><div style="background:#fff;border:1px solid #e2e8f0;border-radius:10px;padding:16px">
<h4 style="margin:0 0 10px">基本情報</h4><table>
<tr><td style="color:#64748b">所在地</td><td>〒108-0075 東京都港区港南2-16-4 品川グランドセントラルタワー8F</td></tr>
<tr><td style="color:#64748b">代表電話</td><td>03-0000-8210</td></tr><tr><td style="color:#64748b">担当者</td><td>西村 孝（情報システム部 部長）</td></tr>
<tr><td style="color:#64748b">担当者メール</td><td>t.nishimura@minato-logi.example.com</td></tr><tr><td style="color:#64748b">担当者携帯</td><td>080-0000-1923</td></tr>
<tr><td style="color:#64748b">年間取引額</td><td>¥18,400,000</td></tr><tr><td style="color:#64748b">自社担当</td><td>営業二課 藤田 亮</td></tr></table></div>
<div style="background:#fff;border:1px solid #e2e8f0;border-radius:10px;padding:16px"><h4 style="margin:0 0 6px">対応履歴</h4>{h}
<div style="margin-top:12px;display:flex;gap:8px"><span class="btn">{ic('plus',14)}履歴を追加</span><span class="btn">{ic('mail',14)}メール作成</span><span class="btn">{ic('phone',14)}発信</span></div></div></div></div></div>'''
    return page(body)

@screen('mail-client', 1440, 900)
def _():
    lst = [('長谷川 智子', '【ご確認】12月分請求書の送付について', '10:42', True), ('システム通知', 'パスワードリセットのご案内', '09:15', False), ('前田 健', 'Re: 結合テスト環境の接続情報', '昨日', False),
           ('山口 さくら', '来週の打ち合わせ日程', '昨日', False), ('人事部', '年末調整書類の提出期限', '12/06', False), ('Amazon Web Services', 'Your AWS bill is available', '12/03', False)]
    li = ''.join(f'<div style="padding:10px 14px;border-bottom:1px solid #eef0f3;{"background:#eaf2ff" if s else ""}"><div style="display:flex;justify-content:space-between"><b>{n}</b><span style="color:#8a94a3;font-size:12px">{t}</span></div><div style="font-size:13px">{sub}</div></div>' for n, sub, t, s in lst)
    body = f'''<div style="display:flex;height:100vh"><div style="width:200px;background:#f3f5f8;padding:14px;display:flex;flex-direction:column;gap:12px"><span class="btn pri" style="justify-content:center">{ic('plus',14,'#fff')}新規作成</span>
<div>{ic('mail',16)} 受信トレイ <b style="float:right">12</b></div><div>{ic('star',16)} スター付き</div><div>{ic('doc',16)} 下書き</div><div>{ic('trash',16)} ゴミ箱</div><hr style="border:0;border-top:1px solid #dde"><div style="font-size:12px;color:#8a94a3">sato.k@corp.example.com</div></div>
<div style="width:360px;border-right:1px solid #e4e7eb">{li}</div><div style="flex:1;padding:20px 26px"><h3 style="margin:0">【ご確認】12月分請求書の送付について</h3>
<div style="display:flex;gap:10px;align-items:center;margin:12px 0">{av('長', '#db2777')}<div><b>長谷川 智子</b> &lt;t.hasegawa@kasumi-design.example.com&gt;<div style="font-size:12px;color:#8a94a3">宛先: 佐藤 健一 &lt;sato.k@corp.example.com&gt;　2026年12月9日 10:42</div></div><span style="flex:1"></span>{ic('clip',16)}{ic('star',16)}{ic('more',16)}</div>
<div style="line-height:1.9">佐藤様<br><br>いつもお世話になっております。株式会社カスミデザインの長谷川です。<br>12月分の請求書（請求書番号 INV-2026-1209-07）を添付にてお送りいたします。<br>お支払い期日は2026年12月28日です。お振込先は下記口座までお願いいたします。<br><br>　みずなみ銀行 渋谷支店 普通 1234567 カ）カスミデザイン<br><br>ご不明な点がございましたら、お気軽にご連絡ください。<br><br>――――――――――――――――<br>株式会社カスミデザイン 経理部<br>長谷川 智子<br>〒150-0002 東京都渋谷区渋谷3-12-18 渋谷南ビル5F<br>TEL 03-0000-4419 / 携帯 090-0000-7720<br>――――――――――――――――</div>
<div class="btn" style="margin-top:14px">{ic('doc',16)} 請求書_INV-2026-1209-07.pdf（182KB）</div></div></div>'''
    return page(body)

@screen('chat-workspace', 1440, 900)
def _():
    msgs = [('前', '#0ea5e9', '前田 健', '14:02', '結合テスト環境つながらないです。誰か接続情報わかります？'),
            ('岡', '#16a34a', '岡本 玲奈', '14:05', 'stg のDBはこれです👇<br><code style="background:#f1f5f9;padding:6px 8px;display:block;margin-top:4px;border-radius:4px">postgres://app_user:Kx9#mR2v!qLp@stg-db01.internal.corp.example:5432/orders</code>'),
            ('前', '#0ea5e9', '前田 健', '14:06', 'ありがとうございます！APIのほうは？'),
            ('岡', '#16a34a', '岡本 玲奈', '14:08', 'ヘッダーにこれ付けてください<br><code style="background:#f1f5f9;padding:6px 8px;display:block;margin-top:4px;border-radius:4px">Authorization: Bearer 7f3c9a1e5b8d2f6a0c4e9b7d3a1f5c8e2b6d0a9f</code>'),
            ('藤', '#f97316', '藤田 亮', '14:11', '@岡本 玲奈 チャンネルにキー貼るのはNGです！すぐローテーションしてください🙏'),
            ('岡', '#16a34a', '岡本 玲奈', '14:12', 'すみません、消して再発行します。前田さんにはDMで送ります')]
    m = ''.join(f'<div style="display:flex;gap:10px;padding:8px 0">{av(a, c)}<div style="flex:1"><b>{n}</b> <span style="color:#94a3b8;font-size:12px">{t}</span><div>{x}</div></div></div>' for a, c, n, t, x in msgs)
    chans = ['general', 'random', 'dev-backend', 'qa-結合テスト', 'release', 'sales-東日本']
    ch = ''.join(f'<div style="padding:4px 10px;border-radius:4px;{"background:#1164a3;color:#fff" if c == "qa-結合テスト" else ""}">{ic("hash",14)} {c}</div>' for c in chans)
    dm = ''.join(f'<div style="padding:4px 10px;display:flex;gap:8px;align-items:center">{av(a, c)}{n}</div>' for a, c, n in [('前', '#0ea5e9', '前田 健'), ('藤', '#f97316', '藤田 亮'), ('山', '#a855f7', '山口 さくら')])
    body = f'''<div style="display:flex;height:100vh"><div style="width:70px;background:#3f0e40;display:flex;flex-direction:column;align-items:center;gap:20px;padding-top:16px;color:#e9d5ff">{av('ア', '#a21caf')}{ic('home',22)}{ic('mail',22)}{ic('bell',22)}{ic('more',22)}</div>
<div style="width:250px;background:#4a154b;color:#e9d5ff;padding:12px 8px;display:flex;flex-direction:column;gap:2px"><b style="color:#fff;padding:4px 10px 12px">アオバ開発</b><div style="padding:4px 10px;font-size:12px">チャンネル</div>{ch}<div style="padding:12px 10px 4px;font-size:12px">ダイレクトメッセージ</div>{dm}</div>
<div style="flex:1;display:flex;flex-direction:column"><div class="top"><b>{ic('hash',16)} qa-結合テスト</b><span style="color:#94a3b8">12人</span><span style="flex:1"></span>{ic('search')}{ic('users')}{ic('more')}</div>
<div style="flex:1;padding:12px 20px">{m}</div><div style="margin:12px 20px;border:1px solid #cbd5e1;border-radius:8px;padding:12px;color:#94a3b8;display:flex;gap:10px">{ic('plus')} #qa-結合テスト へのメッセージ<span style="flex:1"></span>{ic('smile')}{ic('clip')}</div></div></div>'''
    return page(body)

TERM_CSS = '.t{background:#1e1e2e;color:#cdd6f4;font-family:"M PLUS 1 Code",monospace;font-size:15px;line-height:1.55;height:100vh;padding:0}.bar{background:#313244;display:flex;gap:8px;padding:8px 12px;align-items:center}.dot{width:12px;height:12px;border-radius:50%}.p{color:#a6e3a1}.y{color:#f9e2af}.r{color:#f38ba8}.b{color:#89b4fa}'

@screen('terminal-deploy', 1280, 800)
def _():
    lines = '''<span class="p">kenta@dev-wks-014</span>:<span class="b">~/repos/order-api</span>$ export AWS_ACCESS_KEY_ID=AKIAIOSFODNN7EXAMPLE
<span class="p">kenta@dev-wks-014</span>:<span class="b">~/repos/order-api</span>$ export AWS_SECRET_ACCESS_KEY=wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY
<span class="p">kenta@dev-wks-014</span>:<span class="b">~/repos/order-api</span>$ ./scripts/deploy.sh staging
<span class="y">[INFO]</span> デプロイ先: staging (ap-northeast-1)
<span class="y">[INFO]</span> ビルド中… イメージ 123456789012.dkr.ecr.ap-northeast-1.amazonaws.com/order-api:2026.12.09-1
<span class="y">[INFO]</span> 接続先 DB: stg-db01.internal.corp.example (10.20.4.17)
<span class="r">[WARN]</span> 環境変数 SLACK_NOTIFY_TOKEN が未設定のため通知をスキップします
<span class="y">[INFO]</span> マイグレーション 20261208_add_member_rank を適用しました
<span class="y">[INFO]</span> ヘルスチェック OK  https://stg-api.corp.example/health  (応答 182ms)
<span class="p">kenta@dev-wks-014</span>:<span class="b">~/repos/order-api</span>$ curl -s -H "Authorization: Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ1LTEwMDI0OCIsIm5hbWUiOiLpnZLmnKgg576O56mCIiwiaWF0IjoxNzk2ODAwMDAwfQ.Zm9vYmFyYmF6cXV4ZXhhbXBsZXNpZ25hdHVyZQ" \\
    https://stg-api.corp.example/v1/members/100248 | jq .
{
  "member_id": "100248",
  "name": "青木 美穂",
  "email": "miho.aoki@example.net",
  "tel": "090-0000-5128",
  "zip": "158-0094",
  "address": "東京都世田谷区玉川3-17-1",
  "rank": "gold",
  "last_login_ip": "203.0.113.45"
}
<span class="p">kenta@dev-wks-014</span>:<span class="b">~/repos/order-api</span>$ █'''
    body = f'<div class="t"><div class="bar"><span class="dot" style="background:#f38ba8"></span><span class="dot" style="background:#f9e2af"></span><span class="dot" style="background:#a6e3a1"></span><span style="flex:1;text-align:center;color:#a6adc8;font-size:13px">kenta@dev-wks-014: ~/repos/order-api</span></div><pre style="margin:0;padding:12px 16px;white-space:pre-wrap;word-break:break-all;font:inherit">{lines}</pre></div>'
    return page(body, TERM_CSS)

@screen('editor-env', 1440, 900)
def _():
    src = '''<span class="c"># ===== 本番環境設定（コミット禁止）=====</span>
<span class="k">APP_ENV</span>=production
<span class="k">APP_URL</span>=https://shop.example.com
<span class="c"># データベース（担当: 岡本）</span>
<span class="k">DB_HOST</span>=prd-db-primary.internal.corp.example
<span class="k">DB_PORT</span>=5432
<span class="k">DB_USER</span>=shop_admin
<span class="k">DB_PASSWORD</span>=Tq7!vN2@pXe9#Lw4
<span class="c"># 決済（テストキー）</span>
<span class="k">STRIPE_SECRET_KEY</span>=sk_test_51QzX8kLmN3pR7tV2wY6aB9cD4eF0gH5jK1mN8pQ3rS
<span class="k">STRIPE_WEBHOOK_SECRET</span>=whsec_9Fk2Lm7Qp4Rt8Vx1Zb6Nc3Hd5Js0Wa
<span class="c"># メール送信</span>
<span class="k">SMTP_HOST</span>=smtp.corp.example
<span class="k">SMTP_USER</span>=noreply@shop.example.com
<span class="k">SMTP_PASS</span>=mail-Pass-2026-Winter
<span class="c"># 管理者通知先</span>
<span class="k">ADMIN_EMAIL</span>=sasaki.misaki@corp.example.com
<span class="k">JWT_SIGNING_KEY</span>=3b9f1d7a5c2e8f4b6a0d9c3e7f1b5a8d2c6e0f4a9b3d7c1e5f8a2b6d0c4e9f3
<span class="k">SENTRY_DSN</span>=https://8f2c4a6e1b3d5f7a9c0e2b4d6f8a1c3e@o123456.ingest.sentry.example/4508812'''
    n = src.count('\n') + 1
    nums = '\n'.join(str(i) for i in range(1, n + 1))
    tree = ''.join(f'<div style="padding:3px 10px;{"background:#37373d" if f == ".env.production" else ""}">{ic("doc" if "." in f else "folder",14)} {f}</div>' for f in ['src', 'migrations', 'scripts', '.env.example', '.env.production', 'docker-compose.yml', 'package.json', 'README.md'])
    body = f'''<div style="display:flex;height:100vh;background:#1e1e1e;color:#d4d4d4;font-size:13px"><div style="width:48px;background:#333;display:flex;flex-direction:column;align-items:center;gap:22px;padding-top:14px;color:#858585">{ic('doc',22)}{ic('search',22)}{ic('git',22)}{ic('bug',22)}{ic('box',22)}<span style="flex:1"></span>{ic('users',22)}{ic('gear',22)}</div>
<div style="width:230px;background:#252526;padding-top:8px"><div style="padding:4px 10px;font-size:11px;letter-spacing:.05em">エクスプローラー</div><div style="padding:4px 10px;font-weight:700">ORDER-API</div>{tree}</div>
<div style="flex:1;display:flex;flex-direction:column"><div style="display:flex;background:#2d2d2d"><div style="padding:8px 14px;background:#1e1e1e">.env.production {ic('x',12)}</div><div style="padding:8px 14px;color:#969696">deploy.sh</div></div>
<div style="display:flex;flex:1;font-family:'M PLUS 1 Code',monospace;font-size:15px;line-height:1.6"><pre style="margin:0;padding:10px 12px;color:#858585;text-align:right">{nums}</pre><pre style="margin:0;padding:10px 6px;flex:1">{src}</pre></div>
<div style="background:#007acc;color:#fff;padding:3px 12px;display:flex;gap:16px;font-size:12px">{ic('git',12,'#fff')} main*<span style="flex:1"></span><span>行 8、列 22</span><span>UTF-8</span><span>Properties</span></div></div></div>'''
    return page(body, '.c{color:#6a9955}.k{color:#9cdcfe}')

@screen('invoice', 1240, 1754)
def _():
    items = [('Webサイト保守（12月分）', '1', '式', '¥120,000'), ('UIデザイン修正 会員登録画面', '16', '時間', '¥128,000'), ('サーバー監視オプション', '1', '式', '¥30,000')]
    tr = ''.join(f'<tr><td>{a}</td><td style="text-align:right">{b}</td><td>{c}</td><td style="text-align:right">{d}</td></tr>' for a, b, c, d in items)
    body = f'''<div style="padding:90px 100px;font-family:'Noto Serif JP',serif;font-size:17px;line-height:1.7"><div style="text-align:center;font-size:34px;letter-spacing:.5em;margin-bottom:40px">請求書</div>
<div style="display:flex;justify-content:space-between"><div><div style="font-size:22px;border-bottom:2px solid #333;padding-bottom:4px">株式会社アオバ商事　御中</div><div style="margin-top:6px">経理部　佐藤 健一 様</div></div>
<div style="text-align:right">請求書番号　INV-2026-1209-07<br>発行日　2026年12月9日<br>登録番号　T1234567890123</div></div>
<div style="display:flex;justify-content:space-between;margin-top:40px"><div><div>下記のとおりご請求申し上げます。</div><div style="font-size:26px;margin-top:14px;border-bottom:3px double #333">ご請求金額　¥305,800-（税込）</div><div style="margin-top:10px">お支払期限　2026年12月28日</div></div>
<div style="position:relative;text-align:right">株式会社カスミデザイン<br>〒150-0002<br>東京都渋谷区渋谷3-12-18 渋谷南ビル5F<br>TEL 03-0000-4419<br>担当　長谷川 智子<span style="position:absolute;right:-10px;top:4px;width:72px;height:72px;border:3px solid #d32f2f;border-radius:6px;color:#d32f2f;display:grid;place-items:center;font-size:15px;line-height:1.1;transform:rotate(-6deg);opacity:.85">カスミ<br>デザイン<br>之印</span></div></div>
<table style="margin-top:44px;font-size:16px"><tr><th style="font-size:15px">品目</th><th style="text-align:right;font-size:15px">数量</th><th style="font-size:15px">単位</th><th style="text-align:right;font-size:15px">金額</th></tr>{tr}
<tr><td></td><td></td><td>小計</td><td style="text-align:right">¥278,000</td></tr><tr><td></td><td></td><td>消費税（10%）</td><td style="text-align:right">¥27,800</td></tr><tr><td></td><td></td><td><b>合計</b></td><td style="text-align:right"><b>¥305,800</b></td></tr></table>
<div style="margin-top:50px;border:1px solid #999;padding:18px 22px"><b>お振込先</b><br>みずなみ銀行　渋谷支店（店番 123）　普通預金　1234567<br>口座名義　カ）カスミデザイン<br><span style="font-size:14px">※振込手数料は貴社にてご負担ください。</span></div>
<div style="margin-top:30px;font-size:14px">備考：本件に関するお問い合わせは t.hasegawa@kasumi-design.example.com までご連絡ください。</div></div>'''
    return page(body)

@screen('browser-devtools', 1440, 900)
def _():
    reqs = [('login', 'POST', '200', 'fetch', '1.2 kB', '84 ms'), ('me', 'GET', '200', 'fetch', '0.6 kB', '41 ms'), ('cart?member=100248', 'GET', '200', 'fetch', '2.4 kB', '63 ms'), ('logo.svg', 'GET', '200', 'svg', '3.1 kB', '12 ms'), ('analytics.js', 'GET', '200', 'script', '48 kB', '120 ms')]
    tr = ''.join(f'<tr style="{"background:#e8f0fe" if a == "login" else ""}"><td>{a}</td><td>{b}</td><td>{c}</td><td>{d}</td><td>{e}</td><td>{f}</td></tr>' for a, b, c, d, e, f in reqs)
    body = f'''<div style="height:100vh;display:flex;flex-direction:column;background:#dee1e6"><div style="display:flex;gap:10px;align-items:center;padding:8px 12px">{ic('x',14)}{ic('refresh',16)}<div style="flex:1;background:#fff;border-radius:16px;padding:6px 14px;display:flex;gap:8px;align-items:center">{ic('lock',14)} https://stg-shop.corp.example/mypage?member_id=100248&amp;session=9c1f2e7a</div>{ic('star',16)}{av('健', '#0891b2')}</div>
<div style="display:flex;flex:1;min-height:0"><div style="flex:1;background:#fff;padding:30px 40px"><h2 style="margin:0 0 16px">マイページ</h2><p>ようこそ、<b>青木 美穂</b> さん（会員ID 100248）</p>
<div style="display:grid;grid-template-columns:repeat(3,1fr);gap:14px;margin-top:20px">{''.join(f'<div style="border:1px solid #e5e7eb;border-radius:10px;padding:18px;text-align:center">{ic(i,28,"#2563eb")}<div style="margin-top:8px">{t}</div></div>' for i, t in [('box', '注文履歴'), ('star', 'お気に入り'), ('truck', '配送先'), ('yen', 'ポイント 2,480pt'), ('mail', 'メール設定'), ('lock', 'パスワード変更')])}</div>
<p style="margin-top:22px;color:#6b7280">登録メール miho.aoki@example.net　電話 090-0000-5128</p></div>
<div style="width:600px;background:#fff;border-left:1px solid #ccc;font-size:12px;display:flex;flex-direction:column"><div style="display:flex;gap:16px;padding:6px 10px;border-bottom:1px solid #ddd;color:#555"><span>要素</span><span>コンソール</span><span style="border-bottom:2px solid #1a73e8;color:#1a73e8">ネットワーク</span><span>アプリケーション</span></div>
<table style="font-size:12px"><tr><th>名前</th><th>メソッド</th><th>状態</th><th>種類</th><th>サイズ</th><th>時間</th></tr>{tr}</table>
<div style="padding:8px 10px;border-top:1px solid #ddd;line-height:1.7;font-family:'M PLUS 1 Code',monospace"><b>リクエスト ヘッダー</b><br>cookie: sid=s%3A8hF2kLq9xZ7mVb3nP0rT5wYc.Qe4uI6oA1sD9fG2hJ5kL8zX3cV7bN0mQ<br>authorization: Bearer eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiIxMDAyNDgiLCJlbWFpbCI6Im1paG8uYW9raUBleGFtcGxlLm5ldCJ9.c2lnbmF0dXJlLWV4YW1wbGU<br>x-request-id: 4f1d9c2a-7b3e-4e8a-9c6d-2a5b8e1f0c37<br><br><b>ペイロード</b><br>{{"email":"miho.aoki@example.net","password":"Aoki0412!miho","remember":true}}</div></div></div></div>'''
    return page(body)

@screen('dashboard-icons', 1440, 900)
def _():
    cards = [('cart', '本日の注文', '142件', '#2563eb'), ('yen', '本日の売上', '¥1,284,300', '#16a34a'), ('users', '新規会員', '38人', '#9333ea'), ('truck', '未発送', '27件', '#ea580c')]
    cc = ''.join(f'<div style="background:#fff;border:1px solid #e4e7eb;border-radius:10px;padding:16px;display:flex;gap:14px;align-items:center"><span style="width:44px;height:44px;border-radius:10px;background:{c}1a;display:grid;place-items:center">{ic(i,24,c)}</span><div><div style="color:#616e7c;font-size:12px">{t}</div><div style="font-size:22px;font-weight:700">{v}</div></div></div>' for i, t, v, c in cards)
    bars = ''.join(f'<div style="flex:1;display:flex;flex-direction:column;justify-content:flex-end;align-items:center;gap:4px"><div style="width:60%;height:{h}%;background:#93c5fd;border-radius:4px 4px 0 0"></div><span style="font-size:11px;color:#616e7c">{d}</span></div>' for d, h in [('12/3', 52), ('12/4', 61), ('12/5', 48), ('12/6', 80), ('12/7', 92), ('12/8', 70), ('12/9', 58)])
    quick = ''.join(f'<div style="display:flex;flex-direction:column;align-items:center;gap:6px;padding:12px;border:1px solid #e4e7eb;border-radius:8px">{ic(i,26,"#475569")}<span style="font-size:12px">{t}</span></div>' for i, t in [('plus', '商品登録'), ('down', 'CSV取込'), ('print', '納品書印刷'), ('mail', 'メール配信'), ('chart', '分析'), ('shield', '権限'), ('cloud', 'バックアップ'), ('gear', '設定')])
    c = f'''<div style="display:grid;grid-template-columns:repeat(4,1fr);gap:14px">{cc}</div><div style="display:grid;grid-template-columns:2fr 1fr;gap:14px;margin-top:14px">
<div style="background:#fff;border:1px solid #e4e7eb;border-radius:10px;padding:16px"><b>直近7日の売上</b><div style="display:flex;height:260px;gap:6px;margin-top:10px">{bars}</div></div>
<div style="background:#fff;border:1px solid #e4e7eb;border-radius:10px;padding:16px"><b>クイック操作</b><div style="display:grid;grid-template-columns:repeat(4,1fr);gap:8px;margin-top:10px">{quick}</div></div></div>'''
    return page(admin_shell('ダッシュボード', c, 'ダッシュボード'))

@screen('hr-employee', 1440, 900)
def _():
    body = f'''<div style="display:flex;height:100vh;background:#f4f6f8"><div class="side" style="background:#0b3b5b">{''.join(f'<a class="{"on" if t == "社員情報" else ""}">{ic(i)}{t}</a>' for i, t in [('home', 'ホーム'), ('users', '社員情報'), ('cal', '勤怠'), ('yen', '給与'), ('doc', '申請'), ('gear', '設定')])}</div>
<div style="flex:1;padding:22px 28px"><div style="color:#64748b">人事 / 社員情報 / 詳細</div><div style="display:flex;gap:16px;align-items:center;margin:12px 0 18px">{av('中', '#0e7490')}<div><h2 style="margin:0">中島 優子</h2><div style="color:#64748b">社員番号 E-20180417　経営企画部 主任</div></div></div>
<div style="display:grid;grid-template-columns:1fr 1fr;gap:16px"><div style="background:#fff;border-radius:10px;padding:16px;border:1px solid #e2e8f0"><h4 style="margin:0 0 8px">個人情報</h4><table>
<tr><td style="color:#64748b">フリガナ</td><td>ナカジマ ユウコ</td></tr><tr><td style="color:#64748b">生年月日</td><td>1990年5月18日（36歳）</td></tr><tr><td style="color:#64748b">個人番号</td><td>1234 5678 9011</td></tr>
<tr><td style="color:#64748b">現住所</td><td>〒330-0854 埼玉県さいたま市大宮区桜木町1-7-5</td></tr><tr><td style="color:#64748b">電話</td><td>048-000-2271 / 090-0000-8803</td></tr><tr><td style="color:#64748b">緊急連絡先</td><td>中島 浩（夫）080-0000-6630</td></tr></table></div>
<div style="background:#fff;border-radius:10px;padding:16px;border:1px solid #e2e8f0"><h4 style="margin:0 0 8px">給与・口座</h4><table><tr><td style="color:#64748b">基本給</td><td>¥342,000</td></tr><tr><td style="color:#64748b">振込口座</td><td>さくらば銀行 大宮支店 普通 7654321</td></tr>
<tr><td style="color:#64748b">健康保険証番号</td><td>記号 1201 番号 4587</td></tr><tr><td style="color:#64748b">入社日</td><td>2018年4月17日</td></tr><tr><td style="color:#64748b">社用メール</td><td>y.nakajima@corp.example.com</td></tr></table></div></div></div></div>'''
    return page(body, font="'BIZ UDPGothic'")

@screen('contact-form', 1280, 1100)
def _():
    f = [('お名前', '村上 春香'), ('ふりがな', 'むらかみ はるか'), ('郵便番号', '604-8005'), ('ご住所', '京都府京都市中京区河原町通三条上る恵比須町427'), ('電話番号', '075-000-3349'), ('メールアドレス', 'haruka.murakami@example.com'), ('ご注文番号（お持ちの方）', 'ORD-20261130-002781')]
    rows = ''.join(f'<div style="display:grid;grid-template-columns:220px 1fr;gap:16px;align-items:center;padding:10px 0"><label style="font-weight:500">{l} <span style="color:#dc2626;font-size:12px">必須</span></label><div style="border:1px solid #cbd5e1;border-radius:6px;padding:10px 12px;background:#fff">{v}</div></div>' for l, v in f)
    body = f'''<div style="background:#faf7f2;min-height:100vh"><div style="background:#fff;border-bottom:1px solid #eee;display:flex;align-items:center;gap:20px;padding:14px 60px"><b style="font-size:20px;color:#9a3412">{ic('box',24,'#9a3412')} 茶房こもれび オンラインショップ</b><span style="flex:1"></span>{ic('search')}{ic('users')}{ic('cart')}</div>
<div style="max-width:900px;margin:30px auto;background:#fff;border-radius:12px;padding:30px 40px;border:1px solid #eee"><h2 style="margin:0 0 6px">お問い合わせ（入力内容の確認）</h2><p style="color:#64748b;margin:0 0 16px">以下の内容でよろしければ「送信する」を押してください。</p>{rows}
<div style="display:grid;grid-template-columns:220px 1fr;gap:16px;padding:10px 0"><label style="font-weight:500">お問い合わせ内容</label><div style="border:1px solid #cbd5e1;border-radius:6px;padding:10px 12px;line-height:1.8">11月30日に注文した抹茶セットがまだ届きません。<br>12月12日から出張で不在になるため、それまでに届くか確認したいです。<br>勤務先（京都中央信用金庫 河原町支店）宛てでも受け取り可能です。</div></div>
<div style="display:flex;gap:12px;justify-content:center;margin-top:20px"><span class="btn">戻る</span><span class="btn pri" style="background:#9a3412;border-color:#9a3412">送信する</span></div></div></div>'''
    return page(body)

@screen('app-log', 1440, 900)
def _():
    log = '''2026-12-09T10:21:04.118+09:00 INFO  [http-nio-8080-exec-3] c.e.shop.auth.LoginController - ログイン成功 member_id=100261 email=okada.s@example.jp ip=198.51.100.23
2026-12-09T10:21:04.120+09:00 DEBUG [http-nio-8080-exec-3] c.e.shop.auth.SessionStore - セッション発行 sid=a8Fq2LmZ9xVc7Rb4Nt1Kw6Ey session_ttl=1800
2026-12-09T10:21:09.442+09:00 INFO  [http-nio-8080-exec-7] c.e.shop.order.OrderService - 注文確定 order=ORD-20261209-000142 member=100261 amount=24,800 card=****-****-****-1881
2026-12-09T10:21:09.501+09:00 WARN  [http-nio-8080-exec-7] c.e.shop.mail.Mailer - 送信リトライ to=okada.s@example.jp smtp=smtp.corp.example:587 user=noreply@shop.example.com
2026-12-09T10:21:10.003+09:00 ERROR [scheduler-1] c.e.shop.ship.CarrierClient - 配送API呼び出し失敗 url=https://api.carrier.example/v2/shipments?api_key=ck_live_5f9a2d8e1c7b4a3f6e0d9c2b status=401
2026-12-09T10:21:10.004+09:00 ERROR [scheduler-1] c.e.shop.ship.CarrierClient - payload={"name":"岡田 誠一郎","zip":"602-0881","address":"京都府京都市上京区烏丸通下立売上る","tel":"075-000-1180"}
2026-12-09T10:21:12.777+09:00 INFO  [http-nio-8080-exec-1] c.e.shop.admin.AuditLog - 管理者操作 user=sasaki.misaki action=EXPORT_CSV target=members rows=1284 from=10.20.8.41
2026-12-09T10:21:15.230+09:00 DEBUG [db-pool-2] c.zaxxer.hikari.pool.HikariPool - 接続取得 jdbc:postgresql://prd-db-primary.internal.corp.example:5432/shop user=shop_admin
2026-12-09T10:21:18.902+09:00 INFO  [http-nio-8080-exec-9] c.e.shop.auth.LoginController - ログイン失敗 email=t.ishii1975@example.org ip=192.0.2.188 reason=PASSWORD_MISMATCH count=3
2026-12-09T10:21:20.015+09:00 INFO  [http-nio-8080-exec-4] c.e.shop.api.TokenFilter - Bearer 検証OK sub=100277 jti=6d2b8f4e-1a9c-4e7d-b3f5-0c8a2e6d9b1f'''
    body = f'''<div style="height:100vh;display:flex;flex-direction:column;background:#0b1220;color:#cbd5e1"><div style="display:flex;gap:14px;align-items:center;padding:10px 16px;background:#111a2e">{ic('doc',18,'#93c5fd')}<b style="color:#fff">ログビューア</b><span class="btn" style="background:#1e293b;border-color:#334155;color:#cbd5e1">{ic('filter',14)}shop-api / production</span><span class="btn" style="background:#1e293b;border-color:#334155;color:#cbd5e1">{ic('cal',14)}過去15分</span><span style="flex:1"></span>{ic('refresh',18)}{ic('down',18)}{ic('gear',18)}</div>
<pre style="margin:0;padding:14px 16px;font-family:'M PLUS 1 Code',monospace;font-size:13px;line-height:1.9;white-space:pre-wrap;word-break:break-all">{log}</pre></div>'''
    return page(body)

@screen('mobile-settings', 430, 932)
def _():
    rows = [('wifi', 'Wi-Fi', 'Office-5G'), ('bell', '通知', ''), ('lock', 'プライバシーとセキュリティ', ''), ('cloud', 'バックアップ', 'オン'), ('eye', '画面表示と明るさ', ''), ('shield', 'パスコード', ''), ('phone', 'モバイル通信', ''), ('gear', '一般', '')]
    r = ''.join(f'<div style="display:flex;gap:12px;align-items:center;padding:12px 14px;border-bottom:1px solid #eee"><span style="width:30px;height:30px;border-radius:7px;background:#e0e7ff;display:grid;place-items:center">{ic(i,18,"#4338ca")}</span><span style="flex:1">{t}</span><span style="color:#94a3b8">{v}</span>›</div>' for i, t, v in rows)
    body = f'''<div style="background:#f2f2f7;min-height:100vh;font-size:16px"><div style="display:flex;justify-content:space-between;padding:12px 22px;font-weight:600"><span>9:41</span><span>{ic('wifi',16)} {ic('phone',16)}</span></div><h1 style="margin:10px 18px 14px;font-size:32px">設定</h1>
<div style="margin:0 16px;background:#fff;border-radius:12px;display:flex;gap:12px;align-items:center;padding:12px 14px">{av('山', '#64748b')}<div><b>山田 花子</b><div style="font-size:13px;color:#64748b">アカウント、iCloud、メディアと購入</div></div></div>
<div style="margin:18px 16px;background:#fff;border-radius:12px;overflow:hidden">{r}</div></div>'''
    return page(body)
