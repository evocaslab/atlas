/* i18n of the page controls: the markup and the script are written in Ukrainian; with the language set to English a
   dictionary pass rewrites text, title, aria-label and placeholder of the toolbar, the side panel, the tooltip and the
   dialogs. The model's own text (box labels, descriptions) is never translated. Whole strings are matched first,
   then the FR fragments (pieces of strings the script glues together with names and numbers). */
{const EN={
"Види й мова":"Kinds and language","Мова":"Language","форма":"shape","типова":"default","стереотип":"stereotype","лінія":"line","товщина":"width",
"☰ Меню":"☰ Menu","Масштаб, фільтри й контейнери":"Zoom, filters and containers","Зменшити":"Zoom out","На всю ширину":"Fit width",
"На всю ширину (W)":"Fit width (W)","Вмістити на екран":"Fit to screen","Вмістити на екран (F)":"Fit to screen (F)",
"Справжній розмір":"Actual size","Збільшити":"Zoom in","Тема: авто, світла, темна":"Theme: auto, light, dark",
"Джерело":"Source","усі":"all","Пошук":"Search","назва":"name","сховати решту":"hide the rest","Скинути":"Reset",
"Згорнути все":"Collapse all","Верхній рівень":"Top level","Лишити тільки верхній рівень розгорнутим, вкладені згорнути":"Keep only the top level expanded, collapse the nested ones",
"Пошук (/)":"Search (/)","Пошук елемента":"Find an element","Зберегти вигляд як SVG":"Save the view as SVG","Зберегти вигляд як PNG":"Save the view as PNG",
"Карта":"Map","Мінікарта (M)":"Minimap (M)","Скасувати останню зміну YAML (Ctrl+Z)":"Undo the last YAML change (Ctrl+Z)","Повернути (Ctrl+Y)":"Redo (Ctrl+Y)",
"Потік":"Flow","Скорочення й терміни моделі":"The model's abbreviations and terms","Глосарій":"Glossary",
"✎ Редагувати":"✎ Edit","Змінити текст, додати файли й посилання, виправити лінії":"Edit text, add files and links, fix lines",
"↶ Скасувати":"↶ Discard","Скасувати правки, яких ще немає у файлі":"Discard edits that are not in the file yet",
"Оновити":"Reload","Прочитати YAML і файли з диска ще раз":"Read the YAML and the files from disk again",
"Змінити сам YAML моделі й перемалювати":"Edit the model YAML itself and redraw",
"+ Додати":"+ Add","Додати рамку, джерело або контейнер у YAML":"Add a box, a source or a container to the YAML",
"Натисніть початок, потім кінець лінії":"Click the start, then the end of a line",
"⬇ Зберегти правки":"⬇ Download edits","Завантажити файл правок":"Download the edits file",
"Натисніть на рамку":"Click a box",
"Натисніть на рамку, щоб закріпити весь її шлях і побачити деталі, частини документа, вкладення та приклад. Наведіть курсор, щоб підсвітити сусідні зв'язки. Кнопка «−» у куті контейнера згортає його. Стрілки на клавіатурі переходять між рамками. Вигляд:":
"Click a box to pin its whole path and see details, document parts, attachments and an example. Hover to light up the linked boxes. The «−» button in a container's corner collapses it. Arrow keys move between boxes. View:",
"МБ":"MB","КБ":"KB","Вкладення":"Attachments","— не входить в експорт":"— not in the export","Показати все":"Show all","Згорнути":"Collapse",
"підпис лінії":"line label","Підпис лінії до":"Line label to","✕ лінія":"✕ line","Видалити цю лінію з YAML":"Delete this line from the YAML",
"Видалити лінію з YAML?":"Delete the line from the YAML?","Видалити":"Delete","Гаразд":"OK","Скасувати":"Cancel","Підтвердьте":"Confirm","Увага":"Attention",
"Контейнер":"Container","✎ Редагування (зберігається у файлі правок)":"✎ Editing (saved to the edits file)",
"Назва":"Name","Значок":"Icon","Коли":"When","Колір":"Color","Опис":"Description","Приклад":"Example",
"входить в експорт (--documents marked)":"in the export (--documents marked)","Додати файл":"Add a file","назва посилання":"link name",
"Додати посилання":"Add a link","Потрібні назва й адреса http(s)":"A name and an http(s) address are required",
"довгий текст (окремо, або підпис до файлу чи малюнка)":"long text (alone, or a caption for a file or an image)",
"Довгий текст вкладення":"Long attachment text","Додати текст":"Add text","Потрібні назва й текст":"A name and a text are required",
"Зберегти всі правки у файл":"Save all edits to the file","Закрити (Esc)":"Close (Esc)","Закрити":"Close",
"⤢ Розгорнути":"⤢ Expand","Увімкнути редагування й змінити цей елемент":"Turn editing on and change this element",
"Джерела":"Sources","Скорочення":"Abbreviations","Змінити термін":"Edit the term","Видалити термін з YAML":"Delete the term from the YAML",
"+ Термін":"+ Term","Що всередині":"What is inside","Отримує від":"Receives from","Дає":"Gives","Передає до":"Passes to",
"Приклад не входить в експорт.":"The example is not in the export.","Вміст не входить в експорт.":"The content is not in the export.",
"✎ Змінити частину":"✎ Edit the part","✕ Видалити частину":"✕ Delete the part","+ Частина документа":"+ Document part","✕ прибрати":"✕ remove",
"Скасувати всі правки, яких ще немає у файлі?":"Discard all edits that are not in the file yet?","Скасувати правки":"Discard edits",
"✎ Редагування увімкнено":"✎ Editing on","Натисніть на рамку, щоб змінити її текст, вкладення й лінії":"Click a box to change its text, attachments and lines",
"Зберігаю…":"Saving…","Авто":"Auto","Світла":"Light","Темна":"Dark","Зберегти правки":"Save edits",
"YAML змінився: оновити":"The YAML changed: reload","Файли на диску змінилися. Незбережені правки лишаться після оновлення.":"The files on disk changed. Unsaved edits stay after the reload.",
"Редактор YAML моделі":"Model YAML editor","YAML моделі":"Model YAML","Зберігається лише якщо модель читається й проходить перевірку. Коментарі лишаються.":"Saved only if the model reads and passes validation. Comments are kept.",
"Перевірити й зберегти":"Validate and save","Завантаження…":"Loading…","Структура (YAML)":"Structure (YAML)","оберіть…":"choose…","— без контейнера —":"— no container —",
"✎ Змінити ідентифікатор":"✎ Change the identifier","Змінити ідентифікатор":"Change the identifier",
"Усі посилання в YAML (sources, group, parent, edges) і файлі правок оновляться.":"All references in the YAML (sources, group, parent, edges) and in the edits file will be updated.",
"Перейменувати":"Rename","Новий ідентифікатор":"New identifier","Латинські літери, цифри, підкреслення":"Latin letters, digits, underscore","латиниця, цифри, _":"Latin letters, digits, _",
"Видалити з YAML":"Delete from the YAML","Текст":"Text","Текст із зображеннями":"Text with images","Зображення":"Images","Інше":"Other",
"Частина документа":"Document part","Нова частина документа":"New document part","Зберегти":"Save","Додати":"Add","Формат":"Format",
"Термін глосарія":"Glossary term","Новий термін":"New term","Скорочення (як у назвах)":"Abbreviation (as in the names)","Що означає":"Meaning","Пояснення":"Explanation",
"Змінюю YAML…":"Changing the YAML…","Додати до моделі":"Add to the model","Додати до YAML":"Add to the YAML","Що додати":"What to add",
"Рамку (документ, дані, програма, операція)":"Box (document, data, program, operation)","Ідентифікатор":"Identifier","Іконка":"Icon",
"Вид":"Kind","Документ":"Document","Дані":"Data","Програма":"Program","Операція":"Operation","Колонка":"Column","Збір":"Collection",
"Рамки":"Boxes","Лінії":"Lines","Вхідні дані":"Inputs","Вхідні дані (далі)":"Inputs (cont.)","Результати":"Results","Споживачі":"Consumers",
"Підрозділ або джерело":"Division or source","Група":"Group","Дані, не файл":"Data, not a file","Коли приходить (під рамкою):":"When it arrives (under the box):",
"Формат частини документа:":"Document part format:","щодня":"daily","по факту":"on an event","час не вказано":"time not stated","Джерело невідоме":"Source unknown",
"Потік даних від джерела":"Data flow from a source","Колір і значок лінії = джерело,":"Line colour and mark = the source,",
"його видно в рамці зліва;":"shown in the box on the left;","темна лінія = кілька джерел.":"a dark line = several sources.",
"Стрілка показує напрямок потоку.":"The arrow shows the direction of flow.","Вигляд":"View",
"Результат":"Result","Споживач":"Consumer","результат":"result","збір і зберігання":"collection and storage","споживач":"consumer","у:":"in:","джерело невідоме":"source unknown","Додати й перевірити":"Add and validate",
"Натисніть початок лінії, потім її кінець (Esc — вийти)":"Click the start of a line, then its end (Esc to leave)",
"Лінія з’єднує лише рамки (документ, дані, програма, операція), не джерела й не згорнуті контейнери":"A line joins boxes only (document, data, program, operation), not sources or collapsed containers",
"Скасовано":"Cancelled","Нова лінія":"New line","З'єднати":"Connect","Підпис лінії":"Line label","можна порожній":"may be empty",
"Щоб додати файл, увімкніть «✎ Редагувати» і киньте його на рамку.":"To add a file, turn on «✎ Edit» and drop it on a box.",
"Киньте файл на рамку або джерело.":"Drop the file on a box or a source.",
"Лінія з’єднує лише рамки, не джерела й не згорнуті контейнери":"A line joins boxes only, not sources or collapsed containers",
"З’єднати":"Connect","Перенести":"Move","Винести":"Take out","Натисніть, щоб відкрити лінію":"Click to open the line",
"Звідки":"From","Куди":"To","Правка лінії":"Edit the line","Оберіть лінію.":"Choose a line.","Розгорнути все":"Expand all",
"Анімацію вимкнено в системі (зменшення руху).":"Animation is off in the system (reduced motion).",
"Вбудований wasm застарів: перемальовування вимкнено (збірка: just wasm-build)":"The embedded wasm is outdated: redrawing is off (build: just wasm-build)",
"Мова / Language":"Language / Мова","Тема полотна: як у застосунку, світла, темна":"Canvas theme: as the app, light, dark","Мова полотна: як у застосунку, UK, EN":"Canvas language: as the app, UK, EN","Колонки":"Columns","Смуги":"Bands","Орієнтація: колонки чи смуги":"Layout: columns or bands","Розкладка: колонки":"Layout: columns","Розкладка: смуги":"Layout: bands","Шари":"Layers","Розкладка: шари":"Layout: layers",
"Таблиця":"Table","Показати діаграму як дві таблиці":"Show the diagram as two tables","Показано таблицями":"Shown as tables","Показано діаграму":"Shown as a diagram",
"Рамки діаграми":"Diagram boxes","Лінії діаграми":"Diagram lines","Вид":"Kind","Звідки":"From","Куди":"To","Діаграма":"Diagram",
"Шлях":"Path","Лише знайдені рамки та їхній шлях від джерел до споживачів":"Only the found boxes and their path from sources to consumers","Нічого не знайдено":"Nothing found",
"Посилання":"Link","Скопіювати посилання на цей вигляд":"Copy a link to this view","Посилання скопійовано":"Link copied","Не вдалося скопіювати посилання":"Could not copy the link",
"Масштаб PNG":"PNG scale",
/* compare with a git revision */
"⇄ Порівняти":"⇄ Compare","↩ Звичайний вигляд":"↩ Normal view","← Назад до моделі":"← Back to the model","Моделі однакові.":"The models are the same.",
"Порівняти модель із версією з git: додане, видалене, змінене":"Compare the model with a git version: added, removed, changed","Ревізія git":"Git revision","Ревізія git: HEAD, гілка, тег або коміт":"Git revision: HEAD, a branch, a tag or a commit",
"Звичайний вигляд":"Normal view","Спершу вимкніть редагування":"Turn editing off first"};
/* pieces glued to names, numbers and file names; replaced inside a longer text (longest first) */
const FR=[
[", щоб закріпити весь її шлях і побачити деталі, частини документа, вкладення та приклад. Наведіть курсор, щоб підсвітити сусідні зв'язки. Кнопка «−» у куті контейнера згортає його. Стрілки на клавіатурі переходять між рамками. Вигляд: ",", to pin its whole path and see details, document parts, attachments and an example. Hover to light up the linked boxes. The «−» button in a container's corner collapses it. Arrow keys move between boxes. View: "],
["покладіть файл поруч із моделлю й перегенеруйте діаграму","put the file next to the model and regenerate the diagram"],
["» з YAML?\nРазом із нею зникнуть усі її лінії; вкладені рамки та джерела перейдуть до батьківського контейнера, а коробки без джерела стануть «невідоме».","» from the YAML?\nAll its lines go with it; nested boxes and sources move to the parent container, and boxes without a source become «unknown»."],
["» з глосарія в YAML?","» from the glossary in the YAML?"],["» з YAML?","» from the YAML?"],
["Збережено у «","Saved to «"],["Знайдено: ","Found: "],["Видалити частину «","Delete the part «"],["Видалити «","Delete «"],["Перенести «","Move «"],["Винести «","Take «"],
["» з контейнера на верхній рівень?","» out of its container to the top level?"],["» в «","» into «"],
["Провести лінію «","Draw a line «"],["Початок: «","Start: «"],["». Тепер натисніть кінець","». Now click the end"],
[": більше 4 МБ, додайте посилання",": more than 4 MB, add a link instead"],[" змін не збережено у файл"," changes not saved to the file"],
[" змін відновлено з браузера, ще не в файлі"," changes restored from the browser, not in the file yet"],
["Не змінено, файл лишився як був:","Not changed, the file is as it was:"],["Не додано, файл лишився як був:","Not added, the file is as it was:"],
["Не змінено:","Not changed:"],["Не збережено: ","Not saved: "],["Сервер не відповідає: ","The server does not respond: "],
["Не вдалося перемалювати: ","Could not redraw: "],["Перемістити в контейнер: ","Move to a container: "],["Вкладений у ","Nested in "],
["Глосарій (","Glossary ("],["Тут збігається ","Here coincide "],[" ліній: натисніть, щоб обрати"," lines: click to choose one"],
["Лінія: ","Line: "],["Показано: ","Shown: "],["Згорнути або розгорнути: ","Collapse or expand: "],["Розгорнути: ","Expand: "],
[" — згорнуто, натисніть, щоб розгорнути"," — collapsed, click to expand"],[" · згорнуто"," · collapsed"],["Вкладення (","Attachments ("],
[ "Підпис лінії до ","Line label to "],["Порівняння з ","Compared with "],[": змін ",": changes "],["Порівняння: змін ","Comparison: changes "],["Не вдалося порівняти: ","Could not compare: "],["Вигляд: ","View: "],
["Повний екран","Full screen"],["Повний екран (Z)","Full screen (Z)"],["⤡ Вийти","⤡ Exit"],["Вийти з повного екрана (Esc)","Exit full screen (Esc)"],
["↓ Ще нижче","↓ More below"],
["… ще рядків: ","… more lines: "],["… ще файлів: ","… more files: "],["Натисніть — повний текст і шлях у панелі знизу","Click — full text and path in the panel below"],["Натисніть — деталі й шлях у панелі знизу","Click — details and path in the panel below"],
/* a11y begin */
["◐ Контраст: високий","◐ Contrast: high"],["◐ Контраст","◐ Contrast"],["Високий контраст для полотна й панелей (чорне на білому, чітка рамка)","High contrast for the canvas and the panels (black on white, bold outlines)"],
["Ліній немає","No lines"],["Перемалювати не вдалося","Could not redraw"],[": зсув dx ",": offset dx "],
/* a11y end */];
const LK="atlas-diagram-lang",LW="atlas-diagram-wlang";let L="uk",W="auto";try{L=localStorage.getItem(LK)||(/^uk|^ru/i.test(navigator.language||"")?"uk":"en");W=localStorage.getItem(LW)||"auto"}catch(e){}if(!["auto","uk","en"].includes(W))W="auto";
const TB=["title","aria-label","placeholder"],SKIP=n=>n.closest&&n.closest("#lg,#wlg,.ptitle,textarea,pre,script,style");
FR.sort((a,b)=>b[0].length-a[0].length);
const tr=s=>{const t=s.trim();if(!t||!/[А-Яа-яІіЇїЄєҐґ]/.test(t))return s;const lead=s.slice(0,s.indexOf(t)),tail=s.slice(lead.length+t.length);
 if(EN[t]!==undefined)return lead+EN[t]+tail;let r=s;for(const[a,b]of FR)if(r.includes(a))r=r.split(a).join(b);return r};
const mk=roots=>{const SAVED=new Map();let on=false,BUSY=false;
 const doNode=n=>{if(n.nodeType===3){const p=n.parentNode;if(!p||SKIP(p))return;const v=n.nodeValue,o=SAVED.has(n)&&SAVED.get(n).t===v?SAVED.get(n).o:v,r=tr(o);
   if(r!==v){SAVED.set(n,{o,t:r});n.nodeValue=r}}
  else if(n.nodeType===1){if(SKIP(n))return;for(const a of TB){if(!n.hasAttribute||!n.hasAttribute(a))continue;const v=n.getAttribute(a),k=n.__o||(n.__o={}),o=k[a]&&k[a].t===v?k[a].o:v,r=tr(o);
    if(r!==v){k[a]={o,t:r};n.setAttribute(a,r)}}n.childNodes.forEach(doNode)}};
 const MO=new MutationObserver(ms=>{if(!on||BUSY)return;BUSY=true;for(const m of ms){if(m.type==="characterData"||m.type==="attributes")doNode(m.target);else m.addedNodes.forEach(doNode)}BUSY=false});
 const restore=()=>{BUSY=true;for(const[n,v]of SAVED)if(n.nodeValue===v.t)n.nodeValue=v.o;SAVED.clear();
  roots().forEach(r=>[r,...r.querySelectorAll("[title],[aria-label],[placeholder]")].forEach(e=>{if(!e.__o)return;for(const a of TB)if(e.__o[a]&&e.getAttribute(a)===e.__o[a].t)e.setAttribute(a,e.__o[a].o);e.__o=null}));BUSY=false};
 return l=>{on=l==="en";if(on){BUSY=true;roots().forEach(doNode);BUSY=false;MO.disconnect();roots().forEach(r=>MO.observe(r,{childList:true,subtree:true,characterData:true,attributes:true,attributeFilter:TB}))}
  else{MO.disconnect();restore()}}};
const appT=mk(()=>[$("z"),$("p"),$("t"),...[...document.body.children].filter(c=>c.id!=="d"&&c.tagName!=="SCRIPT")]),wsT=mk(()=>[$("d")]);
const eff=()=>W==="auto"?L:W;
const setLang=l=>{L=l;try{localStorage.setItem(LK,l)}catch(e){}document.documentElement.lang=l;lbl($("lg"),"globe",l.toUpperCase());appT(l);wsT(eff())};
const setW=w=>{W=w;try{localStorage.setItem(LW,w)}catch(e){}lbl($("wlg"),["canvas","globe"],w==="auto"?"=":w.toUpperCase());wsT(eff())};
$("lg").onclick=()=>setLang(L==="en"?"uk":"en");
$("wlg").onclick=()=>setW(W==="auto"?"uk":W==="uk"?"en":"auto");
window.atlasLang={get:()=>[L,W],set:(l,w)=>{if(w&&["auto","uk","en"].includes(w))setW(w);if(l&&["uk","en"].includes(l))setLang(l)}};
setLang(L);setW(W);}
