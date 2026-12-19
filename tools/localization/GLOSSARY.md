# Localization Glossary

Authoritative product terminology mined from the shipped catalogs (`crates/tc-ui/assets/i18n/` and `crates/tc-ui/assets/i18n-rebuild/`). Match these terms so screens stay consistent across tools.

## Protected tokens (keep verbatim)

Keep these untranslated in every language:

- **Product & service names:** `translationCore`, `translationCore4`, `translationCore 4`, `tC4`, `unfoldingWord`, `Door43`, `Aquifer`, `BT Servant`
- **Formats & standards:** `Scripture Burrito`, `USFM`, `USB`, `PDF`, `UTF-8`
- **File paths & extensions:** `ingredients/tc/project.json`, `.usfm`, `.sfm`, `.txt`, `.zip`, `.json`
- **Placeholders:** every `{name}` token — preserve exact spelling, casing, braces, and occurrence count (reposition for natural grammar)
- **URLs & HTML tags:** preserve every `https://...` URL and HTML tag verbatim

## Distinctions that must stay separate

| Concept A | Concept B | Why they stay separate |
|---|---|---|
| **Pin** (`draft.pinned`, `fix.repin.*`) | **Install** (`fix.repin.installed`) | A resource can be *installed* on this computer without being *pinned* to a project. In Arabic (tC4 #730): **pin** = `اعتمد` / `مُعتمَد`; **install** = `ثبّت` / `مثبّت`. |
| **Sync** (`home.sync`) | **Exchange** (`exchange.*`) | *Sync* talks to Door43 over the internet; *Exchange* saves/receives a file on a USB stick or folder offline. |
| **Check** (`nav.check`, `review.tab.checks`) | **Review** (`export.review`, `conflicts.title`) | *Check* is a Bible translation checking tool (tN/tW/tQ); *Review* resolves conflicts or inspects changes before importing/exporting. |
| **Cancel** (`*.cancel`) | **Discard** (`drafts.offer.discard`) | *Cancel* aborts a dialog or edit; *Discard* throws away a recovered unsaved draft. |
| **Book** (biblical) | **File** | In Arabic use `سفر` (pl. `أسفار`), never `كتاب`; in Indonesian use `kitab`, never `buku`. |

**Known collision: Check and Review in `es-419`, `ru` and `ar`.** The shipped catalogs use one word for both:
`nav.check` (`i18n/`) and `export.review` (`i18n-rebuild/`) are `Revisar` (es-419), `Проверить` (ru) and `مراجعة` (ar).
The Check and Review rows below (marked †) record that shipped word. They are not a rule to reuse it. The key tells you
which sense a string has: `nav.check` and `review.tab.checks` mean Check, and `export.review` and `conflicts.title` mean Review.
The catalogs already keep the two apart in some strings: `review.tab.checks` is `Verificaciones`, `Проверки` and `الفحوصات`,
and the ru `conflicts.title` is `Просмотреть конфликты`. In a new Check or Review string in these languages, do not use the
shared word for both senses. If you cannot tell which word to use, list the key in your pull request for that language's reviewer.

## Core UI & domain terms

| English | `es-419` | `fr` | `pt-BR` | `id` | `ru` | `uk` | `ar` | `hi` | `vi` |
|---|---|---|---|---|---|---|---|---|---|
| Translate (tool) | Traducir | Traduire | Traduzir | Terjemahkan | Переводить | Перекладати | ترجمة | अनुवाद | Dịch |
| Check (tool) | Revisar† | Vérifier | Verificar | Periksa | Проверить† | Перевірити | مراجعة† | जाँच | Kiểm tra |
| Align (tool) | Alinear | Aligner | Alinhar | Selaraskan | Выровнять | Вирівняти | محاذاة | संरेखण | Căn chỉnh |
| Understand (tool) | Comprender | Comprendre | Compreender | Pahami | Понять | Зрозуміти | فهم | समझें | Thấu hiểu |
| Book (Bible) | libro | livre | livro | kitab | книга | книга | سفر | पुस्तक | sách |
| Chapter | capítulo | chapitre | capítulo | pasal | глава | розділ | أصحاح | अध्याय | chương |
| Verse | versículo | verset | versículo | ayat | стих | вірш | آية | पद | câu |
| Alignment | alineación | alignement | alinhamento | penyelarasan / penjajaran | выравнивание | вирівнювання | محاذاة | संरेखण | căn chỉnh |
| Word bank | banco de palabras | banque de mots | banco de palavras | bank kata | банк слов | банк слів | بنك الكلمات | शब्द बैंक | kho từ / ngân hàng từ |
| Versification | versificación | versification | versificação | versifikasi | система нумерации | система нумерації | ترقيم الآيات | पद क्रमांकन | đánh số câu |
| Source texts | textos fuente | textes sources | textos-fonte | teks sumber | исходные тексты | вихідні тексти | النصوص المصدرية | स्रोत पाठ | văn bản nguồn |
| Pinned | fijada | épinglée | fixada | disematkan | закреплено | закріплено | مُعتمَد | पिन किया गया | đã ghim |
| Re-pin | Fijar de nuevo | Réépingler | Refixar | Sematkan ulang | Закрепить заново | Закріпити знову | تغيير الاعتماد | फिर से पिन करें | Ghim lại |
| Installed | instalada | installée | instalado | terpasang | установлено | встановлено | مثبّت | स्थापित | đã cài đặt |
| Sync | sincronizar | synchroniser | sincronizar | sinkronkan | синхронизировать | синхронізувати | مزامنة | सिंक | đồng bộ |
| Conflict | conflicto | conflit | conflito | konflik | конфликт | конфлікт | تعارض | विरोध / टकराव | xung đột |
| History | Historial | Historique | Histórico | Riwayat | История | Історія | السجل | इतिहास | Lịch sử |
| Teammate | compañero de equipo | coéquipier | colega de equipe | rekan tim | коллега | колега | زميل في الفريق | साथी | đồng đội |
| Draft (unsaved) | borrador | brouillon | rascunho | draf | черновик | чернетка | مسودة | ड्राफ्ट / मसौदा | bản nháp |
| Settings | Configuración | Paramètres | Configurações | Pengaturan | Настройки | Налаштування | الإعدادات | सेटिंग / सेटिंग्स | Cài đặt |
| Saved | Guardado | Enregistré | Salvo | Disimpan | Сохранено | Збережено | تم الحفظ | सहेजा गया | Đã lưu |
| Cancel | Cancelar | Annuler | Cancelar | Batal | Отмена | Скасувати | إلغاء | रद्द करें | Hủy |
| Close | Cerrar | Fermer | Fechar | Tutup | Закрыть | Закрити | إغلاق | बंद करें | Đóng |
| Discard | Descartar | Ignorer | Descartar | Buang | Отклонить | Відхилити | تجاهل | छोड़ें | Hủy bỏ |
| Restore | Restaurar | Restaurer | Restaurar | Pulihkan | Восстановить | Відновити | استعادة | पुनर्स्थापित करें | Khôi phục |
| Review | Revisar† | Examiner | Revisar | Tinjau | Проверить† | Переглянути | مراجعة† | समीक्षा करें | Xem lại |
| Clear selection | Borrar selección | Effacer la sélection | Limpar seleção | Hapus pilihan | Очистить выбор | Очистити вибір | مسح التحديد | चयन साफ़ करें | Xóa lựa chọn |
| Notices | Avisos | Avis | Avisos | Pemberitahuan | Уведомления | Сповіщення | الإشعارات | सूचनाएँ | Thông báo |
| Detached | Desvinculados | Détachés | Desvinculados | Terpisah | Отсоединённые | Від’єднані | المفصولة | अलग किए गए | Mục rời |
