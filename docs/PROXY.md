# Radial Launcher — Media Proxy (اختياري، مرحلة لاحقة)

## الهدف
إنهاء الحاجة لمفاتيح API عند المستخدم النهائي. الـ Cloudflare Worker هو اللي يمسك
مفاتيح IGDB وSteamGridDB (كـ Secrets) ويردّ على اللانشر بنتيجة جاهزة. اللانشر يقرأ
**Base URL فقط** من Settings > "Media Proxy URL". الفاضي = معطّل.

## العقد (Contract)
```
GET {base}/resolve?name={rawName}&candidates={urlencoded json array}
→ 200 { found, title, genre, description, logoUrl, coverUrl, posterUrl,
        video: { url, type, alternatives: [] },
        backgroundCandidates: [ { url, source, width, height, panoramic } ] }
```
- `found: false` = مفيش نتيجة، واللانشر يكمل السلسلة عادي (IGDB المحلي، Wikipedia، Local fallback).
- `video.type` مدعوم: `youtube` (id مش رابط كامل) — الـ alternatives بتجرب بالترتيب لو
  الأول مش قابل للتضمين.
- `backgroundCandidates` بترتيب الأولوية، واللانشر بيقيّم الأبعاد (16:9 قريب، عرض >= 1600
  يفضّل، أقل من 1280 يترفض) قبل ما يختار.

## التشغيل
```bash
cd proxy
npm install -g wrangler   # أو npx wrangler
wrangler deploy
wrangler secret put IGDB_CLIENT_ID
wrangler secret put IGDB_CLIENT_SECRET
wrangler secret put STEAMGRIDDB_API_KEY
```
`wrangler.toml` أدنى حد:
```toml
name = "radial-launcher-media"
main = "worker.js"
compatibility_date = "2024-01-01"
```

## الحماية اللي بيوفرها الـ worker
- **مفاتيح**: بس كـ Cloudflare Secrets — مش في كود منشور ولا في العميل.
- **كاش 24 ساعة** لكل لعبة (Cache API keyed بالاسم) + كاش لتوكين IGDB قبل انتهائه.
- **Rate limit لكل IP**: نافذة ثابتة 10 دقائق / 60 طلب (عدّل `RATE_LIMIT` في worker.js).
- **401/403/429** بترجع من الـ worker بنفس التصنيف اللي اللانشر بيعرضه في Test keys
  والـ media report.
