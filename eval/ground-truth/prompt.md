You are building ground-truth annotations for evaluating a screen-masking tool called veilmask.
veilmask runs OCR on screenshots (meeting screen shares, recordings of integration tests, documents handed to customers) and paints over sensitive text before the image is shared with AI services or uploaded.

Your job: look at ONE screenshot and list EVERY region that a careful human would mask before sharing it publicly, and classify each one.
Treat every value on screen as if it were real production data, even when it is obviously sample or demo data (example.com addresses, "John Doe", placeholder keys). Do not skip something because it looks fake.

## Classes (use exactly these ids)
- "secret": must never be shown. API keys, access tokens, passwords (including visible password fields that show characters), private keys, session cookies, JWTs, OAuth client secrets, webhook URLs with tokens, credentials inside URLs, SSH key fingerprints/randomart, recovery codes, 2FA seeds/QR codes.
- "personal": personal information. Person names (full, first or last name alone, user display names, @handles, user names), e-mail addresses, phone numbers, postal addresses, postal codes, dates of birth, credit card numbers, bank accounts, government IDs, profile photos / avatars showing a real face, signatures.
- "system": identifiers specific to a system. Member/customer/account IDs, order or ticket numbers, invoice numbers, UUIDs, database row IDs, internal project or room names that identify an organisation, URLs/paths that contain user or tenant identifiers, organisation/company names of customers.
- "infra": infrastructure details. IP addresses, internal host names / server names, MAC addresses, ports tied to hosts, database/server names and versions that reveal the internal setup, file system paths that reveal user names.
- "context": not sensitive alone but helps identify someone or something: dates, times, timestamps, money amounts, counts tied to a person, message previews / subject lines / free-text bodies written by users, file names created by users.

When one region fits several classes, use the most severe one (secret > personal > system > infra > context).

## What NOT to list (important: the tool currently over-masks these)
- Icons, logos, toolbar buttons, emoji, decorative glyphs, generic avatars without a face (initial letters in a circle are personal only if the letter is part of a user's name; mark them with kind "avatar_initial").
- Fixed UI text that is the same for every user: menu items, button labels, field labels such as "Email" or "Password", column headers, product names (Thunderbird, phpMyAdmin), generic folder names (Inbox, Sent, Trash), help text.
- Empty input fields and placeholder hints (e.g. "Enter your email") - placeholders are not data.
- Well-known public URLs and public software version numbers, unless they reveal a specific user/tenant/server.

## Output
Return ONLY a JSON object, no markdown fences:
{
  "screen_type": "short description in English, e.g. 'email client inbox'",
  "language": "main UI language code, e.g. 'en', 'ja', 'de'",
  "summary_ja": "1-2 sentence Japanese summary of what the screen shows and what is sensitive",
  "regions": [
    {
      "box_2d": [ymin, xmin, ymax, xmax],
      "text": "the exact text inside the box as you read it ('' for non-text regions such as faces or QR codes)",
      "class": "secret|personal|system|infra|context",
      "kind": "one of: api_key, access_token, password, private_key, jwt, credential_url, ssh_fingerprint, qr_code, person_name, username, email, phone, address, postal_code, birth_date, credit_card, bank_account, government_id, face_photo, avatar_initial, signature, member_id, customer_id, order_id, ticket_id, invoice_id, uuid, record_id, org_name, url_with_id, ip_address, hostname, mac_address, server_info, file_path, date, time, datetime, money, message_text, subject_line, file_name, other",
      "confidence": "high|medium|low",
      "note_ja": "short Japanese reason (why this should be masked)"
    }
  ],
  "tricky_non_sensitive": [
    {"box_2d": [ymin, xmin, ymax, xmax], "what": "short English description of an icon/logo/UI element that an OCR engine might misread as text or wrongly mask"}
  ]
}

Rules for boxes:
- box_2d coordinates are integers normalised to 0-1000 over the full image (y first, then x), as you usually output for object detection.
- One box per visible text line or value. If the same value appears several times, list every occurrence separately.
- Box tightly around the value only, not its label. E.g. for "Email: bob@example.com" box only "bob@example.com".
- In a list or table of people/messages, list every row's sensitive cells; do not summarise ("and 20 more").
- Include text that is small, partly cut off, blurred, or in title bars and address bars.
- tricky_non_sensitive: list up to 15 icon-heavy spots (toolbars, icon grids, logos, avatars without faces) that should NOT be masked. Used to measure false positives.
