/* i18n of the page controls: the markup and the script are written in English; with the language set to Ukrainian a
   dictionary pass rewrites text, title, aria-label and placeholder of the toolbar, the side panel, the tooltip and the
   dialogs (UK: English to Ukrainian). The canvas is drawn in the model's language, so its pass runs both ways: UK for
   Ukrainian, the inverted EN for English. The model's own text (box labels, descriptions) is never translated on
   purpose. Whole strings are matched first, then the UKF fragments (pieces of strings the script glues together with
   names and numbers). */
{const UK={"Kinds and language":"Види й мова","Language":"Мова","shape":"форма","default":"типова","stereotype":"стереотип","line":"лінія","width":"товщина",
"☰ Menu":"☰ Меню","Zoom, filters and containers":"Масштаб, фільтри й контейнери","Zoom out":"Зменшити","Fit width":"На всю ширину",
"Fit width (W)":"На всю ширину (W)","Fit to screen":"Вмістити на екран","Fit to screen (F)":"Вмістити на екран (F)",
"Actual size":"Справжній розмір","Zoom in":"Збільшити","Theme: auto, light, dark":"Тема: авто, світла, темна",
"Source":"Джерело","all":"усі","Search":"Пошук","name":"назва","hide the rest":"сховати решту","Reset":"Скинути",
"Collapse all":"Згорнути все","Top level":"Верхній рівень","Keep only the top level expanded, collapse the nested ones":"Лишити тільки верхній рівень розгорнутим, вкладені згорнути",
"Search (/)":"Пошук (/)","Find an element":"Пошук елемента","Save the view as SVG":"Зберегти вигляд як SVG","Save the view as PNG":"Зберегти вигляд як PNG",
"Map":"Карта","Minimap (M)":"Мінікарта (M)","Undo the last YAML change (Ctrl+Z)":"Скасувати останню зміну YAML (Ctrl+Z)","Redo (Ctrl+Y)":"Повернути (Ctrl+Y)",
"Flow":"Потік","The model's abbreviations and terms":"Скорочення й терміни моделі","Glossary":"Глосарій",
"✎ Edit":"✎ Редагувати","Edit text, add files and links, fix lines":"Змінити текст, додати файли й посилання, виправити лінії",
"↶ Discard":"↶ Скасувати","Discard edits that are not in the file yet":"Скасувати правки, яких ще немає у файлі",
"Reload":"Оновити","Read the YAML and the files from disk again":"Прочитати YAML і файли з диска ще раз",
"Edit the model YAML itself and redraw":"Змінити сам YAML моделі й перемалювати",
"+ Add":"+ Додати","Add a box, a source or a container to the YAML":"Додати рамку, джерело або контейнер у YAML",
"Click the start, then the end of a line":"Натисніть початок, потім кінець лінії",
"⬇ Download edits":"⬇ Зберегти правки","Download the edits file":"Завантажити файл правок",
"Click a box":"Натисніть на рамку",
"Click a box to pin its whole path and see details, document parts, attachments and an example. Hover to light up the linked boxes. The «−» button in a container's corner collapses it. Arrow keys move between boxes. View:":
"Натисніть на рамку, щоб закріпити весь її шлях і побачити деталі, частини документа, вкладення та приклад. Наведіть курсор, щоб підсвітити сусідні зв'язки. Кнопка «−» у куті контейнера згортає його. Стрілки на клавіатурі переходять між рамками. Вигляд:",
"MB":"МБ","KB":"КБ","Attachments":"Вкладення","— not in the export":"— не входить в експорт","Show all":"Показати все","Collapse":"Згорнути",
"line label":"підпис лінії","Line label to":"Підпис лінії до","✕ line":"✕ лінія","Delete this line from the YAML":"Видалити цю лінію з YAML",
"Delete the line from the YAML?":"Видалити лінію з YAML?","Delete":"Видалити","OK":"Гаразд","Cancel":"Скасувати","Confirm":"Підтвердьте","Attention":"Увага",
"Container":"Контейнер","✎ Editing (saved to the edits file)":"✎ Редагування (зберігається у файлі правок)",
"Name":"Назва","Icon":"Значок","When":"Коли","Color":"Колір","Description":"Опис","Example":"Приклад",
"in the export (--documents marked)":"входить в експорт (--documents marked)","Add a file":"Додати файл","link name":"назва посилання",
"Add a link":"Додати посилання","A name and an http(s) address are required":"Потрібні назва й адреса http(s)",
"long text (alone, or a caption for a file or an image)":"довгий текст (окремо, або підпис до файлу чи малюнка)",
"Long attachment text":"Довгий текст вкладення","Add text":"Додати текст","A name and a text are required":"Потрібні назва й текст",
"Save all edits to the file":"Зберегти всі правки у файл","Close (Esc)":"Закрити (Esc)","Close":"Закрити",
"⤢ Expand":"⤢ Розгорнути","Turn editing on and change this element":"Увімкнути редагування й змінити цей елемент",
"Sources":"Джерела","Abbreviations":"Скорочення","Edit the term":"Змінити термін","Delete the term from the YAML":"Видалити термін з YAML",
"+ Term":"+ Термін","What is inside":"Що всередині","Receives from":"Отримує від","Gives":"Дає","Passes to":"Передає до",
"The example is not in the export.":"Приклад не входить в експорт.","The content is not in the export.":"Вміст не входить в експорт.",
"✎ Edit the part":"✎ Змінити частину","✕ Delete the part":"✕ Видалити частину","+ Document part":"+ Частина документа","✕ remove":"✕ прибрати",
"Discard all edits that are not in the file yet?":"Скасувати всі правки, яких ще немає у файлі?","Discard edits":"Скасувати правки",
"✎ Editing on":"✎ Редагування увімкнено","Click a box to change its text, attachments and lines":"Натисніть на рамку, щоб змінити її текст, вкладення й лінії",
"Saving…":"Зберігаю…","Auto":"Авто","Light":"Світла","Dark":"Темна","Save edits":"Зберегти правки",
"The YAML changed: reload":"YAML змінився: оновити","The files on disk changed. Unsaved edits stay after the reload.":"Файли на диску змінилися. Незбережені правки лишаться після оновлення.",
"Model YAML editor":"Редактор YAML моделі","Model YAML":"YAML моделі","Saved only if the model reads and passes validation. Comments are kept.":"Зберігається лише якщо модель читається й проходить перевірку. Коментарі лишаються.",
"Validate and save":"Перевірити й зберегти","Loading…":"Завантаження…","Structure (YAML)":"Структура (YAML)","choose…":"оберіть…","— no container —":"— без контейнера —",
"✎ Change the identifier":"✎ Змінити ідентифікатор","Change the identifier":"Змінити ідентифікатор",
"All references in the YAML (sources, group, parent, edges) and in the edits file will be updated.":"Усі посилання в YAML (sources, group, parent, edges) і файлі правок оновляться.",
"Rename":"Перейменувати","New identifier":"Новий ідентифікатор","Latin letters, digits, underscore":"Латинські літери, цифри, підкреслення","Latin letters, digits, _":"латиниця, цифри, _",
"Delete from the YAML":"Видалити з YAML","Text":"Текст","Text with images":"Текст із зображеннями","Images":"Зображення","Other":"Інше",
"Document part":"Частина документа","New document part":"Нова частина документа","Save":"Зберегти","Add":"Додати","Format":"Формат",
"Glossary term":"Термін глосарія","New term":"Новий термін","Abbreviation (as in the names)":"Скорочення (як у назвах)","Meaning":"Що означає","Explanation":"Пояснення",
"Changing the YAML…":"Змінюю YAML…","Add to the model":"Додати до моделі","Add to the YAML":"Додати до YAML","What to add":"Що додати",
"Box (document, data, program, operation)":"Рамку (документ, дані, програма, операція)","Identifier":"Ідентифікатор",
"Kind":"Вид","Document":"Документ","Data":"Дані","Program":"Програма","Operation":"Операція","Column":"Колонка","Collection":"Збір",
"Boxes":"Рамки","Lines":"Лінії","Inputs":"Вхідні дані","Inputs (cont.)":"Вхідні дані (далі)","Results":"Результати","Consumers":"Споживачі",
"Division or source":"Підрозділ або джерело","Group":"Група","Data, not a file":"Дані, не файл","When it arrives (under the box):":"Коли приходить (під рамкою):",
"Document part format:":"Формат частини документа:","daily":"щодня","on an event":"по факту","time not stated":"час не вказано","Source unknown":"Джерело невідоме",
"Data flow from a source":"Потік даних від джерела","Line colour and mark = the source,":"Колір і значок лінії = джерело,",
"shown in the box on the left;":"його видно в рамці зліва;","a dark line = several sources.":"темна лінія = кілька джерел.",
"The arrow shows the direction of flow.":"Стрілка показує напрямок потоку.","View":"Вигляд",
"Result":"Результат","Consumer":"Споживач","result":"результат","collection and storage":"збір і зберігання","consumer":"споживач","in:":"у:","source unknown":"джерело невідоме","Add and validate":"Додати й перевірити",
"Click the start of a line, then its end (Esc to leave)":"Натисніть початок лінії, потім її кінець (Esc — вийти)",
"A line joins boxes only (document, data, program, operation), not sources or collapsed containers":"Лінія з’єднує лише рамки (документ, дані, програма, операція), не джерела й не згорнуті контейнери",
"Cancelled":"Скасовано","New line":"Нова лінія","Connect":"З'єднати","Line label":"Підпис лінії","may be empty":"можна порожній",
"To add a file, turn on «✎ Edit» and drop it on a box.":"Щоб додати файл, увімкніть «✎ Редагувати» і киньте його на рамку.",
"Drop the file on a box.":"Киньте файл на рамку.",
"A line joins boxes only, not sources or collapsed containers":"Лінія з’єднує лише рамки, не джерела й не згорнуті контейнери",
"Move":"Перенести","Take out":"Винести","Click to open the line":"Натисніть, щоб відкрити лінію",
"From":"Звідки","To":"Куди","Edit the line":"Правка лінії","Choose a line.":"Оберіть лінію.","Expand all":"Розгорнути все",
"Animation is off in the system (reduced motion).":"Анімацію вимкнено в системі (зменшення руху).",
"The embedded wasm is outdated: redrawing is off (build: just wasm-build)":"Вбудований wasm застарів: перемальовування вимкнено (збірка: just wasm-build)",
"Language / Мова":"Мова / Language","Canvas theme: as the app, light, dark":"Тема полотна: як у застосунку, світла, темна","Canvas language: as the app, UK, EN":"Мова полотна: як у застосунку, UK, EN","Canvas language: as the app":"Мова полотна: як у застосунку","Canvas language: UK":"Мова полотна: UK","Canvas language: EN":"Мова полотна: EN","Layout warnings":"Попередження розкладки","Undo the last YAML change":"Скасувати останню зміну YAML","Redo the last YAML change":"Повернути останню зміну YAML","Columns":"Колонки","Bands":"Смуги","Layout: columns or bands":"Орієнтація: колонки чи смуги","Layout: columns":"Розкладка: колонки","Layout: bands":"Розкладка: смуги","Layers":"Шари","Layout: layers":"Розкладка: шари",
"Table":"Таблиця","Show the diagram as two tables":"Показати діаграму як дві таблиці","Shown as tables":"Показано таблицями","Shown as a diagram":"Показано діаграму",
"Diagram boxes":"Рамки діаграми","Diagram lines":"Лінії діаграми","Diagram":"Діаграма",
"Path":"Шлях","Only the found boxes and their path from sources to consumers":"Лише знайдені рамки та їхній шлях від джерел до споживачів","Nothing found":"Нічого не знайдено",
"Link":"Посилання","Copy a link to this view":"Скопіювати посилання на цей вигляд","Link copied":"Посилання скопійовано","Could not copy the link":"Не вдалося скопіювати посилання",
"PNG scale":"Масштаб PNG",
/* compare with a git revision */
"⇄ Compare":"⇄ Порівняти","↩ Normal view":"↩ Звичайний вигляд","← Back to the model":"← Назад до моделі","The models are the same.":"Моделі однакові.",
"Compare the model with a git version: added, removed, changed":"Порівняти модель із версією з git: додане, видалене, змінене","Git revision":"Ревізія git","Git revision: HEAD, a branch, a tag or a commit":"Ревізія git: HEAD, гілка, тег або коміт",
/* written in English since the source flip */
"The source of this data is not known yet. It needs to be found out.":"Для цих даних джерело поки невідоме. Потрібно з'ясувати.",
"normal":"звичайна","solid":"суцільна","dashed":"штрихова","dotted":"крапкова","Could not compare: no picture":"Не вдалося порівняти: немає малюнка",
"Could not redraw; the offset appears once the edits are saved.":"Перемалювати не вдалося; зсув з’явиться після збереження правок.",
"Normal view":"Звичайний вигляд","Turn editing off first":"Спершу вимкніть редагування","Link name":"Назва посилання","Link URL":"Адреса посилання"};
/* pieces glued to names, numbers and file names; replaced inside a longer text (longest first) */
const UKF=[
/* written in English since the source flip */
["Line style to ","Стиль лінії до "],["Line width to ","Товщина лінії до "],["Lines here: ","Ліній тут: "],[", click to choose one",", натисніть, щоб обрати"],
["Lines meeting here: ","Ліній тут: "],["Layout warnings: ","Попередження розкладки: "],["⚠ Layout warnings (","⚠ Попередження розкладки ("],
["The offset {dx: ","Зсув {dx: "],["} is kept with the edits; the lines are redrawn after saving.","} збережеться з правками; лінії перемалюються після збереження."],
[", to pin its whole path and see details, document parts, attachments and an example. Hover to light up the linked boxes. The «−» button in a container's corner collapses it. Arrow keys move between boxes. View: ",", щоб закріпити весь її шлях і побачити деталі, частини документа, вкладення та приклад. Наведіть курсор, щоб підсвітити сусідні зв'язки. Кнопка «−» у куті контейнера згортає його. Стрілки на клавіатурі переходять між рамками. Вигляд: "],
["put the file next to the model and regenerate the diagram","покладіть файл поруч із моделлю й перегенеруйте діаграму"],
["» from the YAML?\nAll its lines go with it; nested boxes and sources move to the parent container, and boxes without a source become «unknown».","» з YAML?\nРазом із нею зникнуть усі її лінії; вкладені рамки та джерела перейдуть до батьківського контейнера, а коробки без джерела стануть «невідоме»."],
["» from the glossary in the YAML?","» з глосарія в YAML?"],["» from the YAML?","» з YAML?"],
["Saved to «","Збережено у «"],["Found: ","Знайдено: "],["Delete the part «","Видалити частину «"],["Delete «","Видалити «"],["Move «","Перенести «"],["Take «","Винести «"],
["» out of its container to the top level?","» з контейнера на верхній рівень?"],["» into «","» в «"],
["Draw a line «","Провести лінію «"],["Start: «","Початок: «"],["». Now click the end","». Тепер натисніть кінець"],
[": more than 4 MB, add a link instead",": більше 4 МБ, додайте посилання"],[" changes not saved to the file"," змін не збережено у файл"],
[" changes restored from the browser, not in the file yet"," змін відновлено з браузера, ще не в файлі"],
["Not changed, the file is as it was:","Не змінено, файл лишився як був:"],["Not added, the file is as it was:","Не додано, файл лишився як був:"],
["Not changed:","Не змінено:"],["Not saved: ","Не збережено: "],["The server does not respond: ","Сервер не відповідає: "],
["Could not redraw: ","Не вдалося перемалювати: "],["Move to a container: ","Перемістити в контейнер: "],["Nested in ","Вкладений у "],
["Glossary (","Глосарій ("],
["Line: ","Лінія: "],["Shown: ","Показано: "],["Collapse or expand: ","Згорнути або розгорнути: "],["Expand: ","Розгорнути: "],
[" — collapsed, click to expand"," — згорнуто, натисніть, щоб розгорнути"],[" · collapsed"," · згорнуто"],["Attachments (","Вкладення ("],
["Line label to ","Підпис лінії до "],["Compared with ","Порівняння з "],[": changes ",": змін "],["Comparison: changes ","Порівняння: змін "],["Could not compare: ","Не вдалося порівняти: "],["View: ","Вигляд: "],
["Full screen","Повний екран"],["Full screen (Z)","Повний екран (Z)"],["⤡ Exit","⤡ Вийти"],["Exit full screen (Esc)","Вийти з повного екрана (Esc)"],
["↓ More below","↓ Ще нижче"],
["… more lines: ","… ще рядків: "],["… more files: ","… ще файлів: "],["Click — full text and path in the panel below","Натисніть — повний текст і шлях у панелі знизу"],["Click — details and path in the panel below","Натисніть — деталі й шлях у панелі знизу"],
/* a11y begin */
["◐ Contrast: high","◐ Контраст: високий"],["◐ Contrast","◐ Контраст"],["High contrast for the canvas and the panels (black on white, bold outlines)","Високий контраст для полотна й панелей (чорне на білому, чітка рамка)"],
["No lines","Ліній немає"],["Could not redraw","Перемалювати не вдалося"],[": offset dx ",": зсув dx "],
/* a11y end */];
const EN={},ENF=UKF.map(([a,b])=>[b,a]);for(const k of Object.keys(UK))EN[UK[k]]=k;
/* a language: its whole strings, its fragments (longest first) and the letters a text needs to be worth a lookup */
const D={uk:[UK,UKF,/[A-Za-z]/],en:[EN,ENF,/[А-Яа-яІіЇїЄєҐґ]/]};
for(const d of Object.values(D))d[1].sort((a,b)=>b[0].length-a[0].length);
const LK="atlas-diagram-lang",LW="atlas-diagram-wlang";let L=(I._model||{}).lang==="uk"?"uk":"en",W="auto";try{L=localStorage.getItem(LK)||L;W=localStorage.getItem(LW)||"auto"}catch(e){}if(!["auto","uk","en"].includes(W))W="auto";
const TB=["title","aria-label","placeholder"],SKIP=n=>n.closest&&n.closest("#lg,#wlg,.ptitle:not(.tr),textarea,pre,script,style");
const tr=(s,[WH,FR,re])=>{const t=s.trim();if(!t||!re.test(t))return s;const lead=s.slice(0,s.indexOf(t)),tail=s.slice(lead.length+t.length);
 if(Object.hasOwn(WH,t))return lead+WH[t]+tail;let r=s;for(const[a,b]of FR)if(r.includes(a))r=r.split(a).join(b);return r};
/* a pass over roots(): active(l) says whether language l needs it; it always starts from the source text */
const mk=(roots,active)=>{const SAVED=new Map();let on=false,BUSY=false,dict=D.uk;
 const doNode=n=>{if(n.nodeType===3){const p=n.parentNode;if(!p||SKIP(p))return;const v=n.nodeValue,o=SAVED.has(n)&&SAVED.get(n).t===v?SAVED.get(n).o:v,r=tr(o,dict);
   if(r!==v){SAVED.set(n,{o,t:r});n.nodeValue=r}}
  else if(n.nodeType===1){if(SKIP(n))return;for(const a of TB){if(!n.hasAttribute||!n.hasAttribute(a))continue;const v=n.getAttribute(a),k=n.__o||(n.__o={}),o=k[a]&&k[a].t===v?k[a].o:v,r=tr(o,dict);
    if(r!==v){k[a]={o,t:r};n.setAttribute(a,r)}}n.childNodes.forEach(doNode)}};
 const MO=new MutationObserver(ms=>{if(!on||BUSY)return;BUSY=true;for(const m of ms){if(m.type==="characterData"||m.type==="attributes")doNode(m.target);else m.addedNodes.forEach(doNode)}BUSY=false});
 const restore=()=>{BUSY=true;for(const[n,v]of SAVED)if(n.nodeValue===v.t)n.nodeValue=v.o;SAVED.clear();
  roots().forEach(r=>[r,...r.querySelectorAll("[title],[aria-label],[placeholder]")].forEach(e=>{if(!e.__o)return;for(const a of TB)if(e.__o[a]&&e.getAttribute(a)===e.__o[a].t)e.setAttribute(a,e.__o[a].o);e.__o=null}));BUSY=false};
 return l=>{MO.disconnect();restore();on=active(l);if(!on)return;dict=D[l];BUSY=true;roots().forEach(doNode);BUSY=false;
  roots().forEach(r=>MO.observe(r,{childList:true,subtree:true,characterData:true,attributes:true,attributeFilter:TB}))}};
/* the controls are English in the source: only Ukrainian needs a pass; the canvas follows the model's language */
const appT=mk(()=>[$("z"),$("p"),$("t"),$("tbl"),...[...document.body.children].filter(c=>!["MAIN","SCRIPT"].includes(c.tagName))],l=>l==="uk"),wsT=mk(()=>[$("d")],()=>true);
const eff=()=>W==="auto"?L:W;
/* the pass skips the language buttons, so the canvas one gets its name here */
const wlN=()=>{const n="Canvas language: "+(W==="auto"?"as the app":W.toUpperCase());$("wlg").setAttribute("aria-label",L==="uk"?tr(n,D.uk):n)};
const setLang=l=>{L=l;try{localStorage.setItem(LK,l)}catch(e){}document.documentElement.lang=l;lbl($("lg"),"globe",l.toUpperCase());wlN();appT(l);wsT(eff())};
const setW=w=>{W=w;try{localStorage.setItem(LW,w)}catch(e){}lbl($("wlg"),["canvas","globe"],w==="auto"?"=":w.toUpperCase());wlN();wsT(eff())};
$("lg").onclick=()=>setLang(L==="en"?"uk":"en");
$("wlg").onclick=()=>setW(W==="auto"?"uk":W==="uk"?"en":"auto");
window.atlasLang={get:()=>[L,W],set:(l,w)=>{if(w&&["auto","uk","en"].includes(w))setW(w);if(l&&["uk","en"].includes(l))setLang(l)}};
setLang(L);setW(W);}
