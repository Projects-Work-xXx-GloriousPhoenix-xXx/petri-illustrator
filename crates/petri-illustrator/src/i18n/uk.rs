//! The interface in Ukrainian. The keys are the English texts as they stand in the code; what is in
//! braces is filled in and may come in another order.

/// Texts of the interface: English, Ukrainian.
pub(super) const TEXTS: &[(&str, &str)] = &[
    // Tools and modes.
    ("Select", "Вибір"),
    ("Place", "Позиція"),
    ("Transition", "Перехід"),
    ("Arc", "Дуга"),
    (
        "Click to select, Shift+click to add, drag empty space to select with a box. Drag selected nodes to move them; Del removes them.",
        "Клацніть, щоб виділити, Shift+клацання додає, протягніть порожнім місцем, щоб виділити рамкою. Тягніть виділені вершини, щоб перемістити; Del їх видаляє.",
    ),
    (
        "Click on empty space to add a place.",
        "Клацніть на порожньому місці, щоб додати позицію.",
    ),
    (
        "Click on empty space to add a transition.",
        "Клацніть на порожньому місці, щоб додати перехід.",
    ),
    (
        "Drag from a place to a transition (or back), or click one and then the other.",
        "Протягніть від позиції до переходу (або назад) чи клацніть одну вершину, а потім другу.",
    ),
    (
        "Click an enabled (green) transition to fire it.",
        "Клацніть дозволений (зелений) перехід, щоб він спрацював.",
    ),
    (
        "Run or Step; transitions firing now are green.",
        "Запуск або Крок; переходи, що спрацьовують зараз, зелені.",
    ),
    ("Edit", "Редагування"),
    ("Draw and change the net", "Малювати та змінювати мережу"),
    ("Token game", "Гра маркерів"),
    (
        "Fire transitions by hand, starting from the initial marking",
        "Запускати переходи вручну, починаючи з початкового маркування",
    ),
    ("Simulation", "Імітація"),
    (
        "Run the net in model time, with delays and statistics",
        "Запустити мережу в модельному часі, із затримками та статистикою",
    ),
    (
        "Make Petri object (Ctrl+G)\nPut the selected nodes into a new object",
        "Створити Петрі-об’єкт (Ctrl+G)\nПомістити виділені вершини в новий об’єкт",
    ),
    (
        "Make Petri object (Ctrl+G)\nSelect nodes first",
        "Створити Петрі-об’єкт (Ctrl+G)\nСпершу виділіть вершини",
    ),
    (
        "Kind of the next arc: {arc_kind}. Click to choose another (or right-click the tool).",
        "Вид наступної дуги: {arc_kind}. Клацніть, щоб вибрати інший (або правою кнопкою на інструменті).",
    ),
    ("Files", "Файли"),
    ("Untitled", "Без назви"),
    ("New net.", "Нова мережа."),
    ("Petri net", "Мережа Петрі"),
    (
        "PNML (PetriObjModelPaint and others)",
        "PNML (PetriObjModelPaint та інші)",
    ),
    // the net is not valid: {e}.
    ("Opened {a}, but: {e}", "Відкрито {a}, але: {e}"),
    ("Opened {a}.", "Відкрито {a}."),
    ("Opened {a}. {b}", "Відкрито {a}. {b}"),
    ("Could not open {a}: {e}", "Не вдалося відкрити {a}: {e}"),
    ("Saved {a}.", "Збережено {a}."),
    ("Could not save {a}: {e}", "Не вдалося зберегти {a}: {e}"),
    ("Unsaved changes", "Незбережені зміни"),
    (
        "Save the changes to “{name}”?",
        "Зберегти зміни в «{name}»?",
    ),
    ("Save", "Зберегти"),
    ("Don't save", "Не зберігати"),
    ("Cancel", "Скасувати"),
    // Messages of the editor.
    (
        "Nodes and arcs of a template instance come from its template: open the template (Templates, on the left) to change them, or Unlink the instance.",
        "Вершини й дуги екземпляра беруться з його шаблону: відкрийте шаблон (Шаблони, ліворуч), щоб змінити їх, або від’єднайте екземпляр.",
    ),
    (
        "Net arranged (Ctrl+Z puts it back).",
        "Мережу впорядковано (Ctrl+Z поверне як було).",
    ),
    (
        "Selection arranged (Ctrl+Z puts it back).",
        "Виділене впорядковано (Ctrl+Z поверне як було).",
    ),
    ("Already arranged.", "Уже впорядковано."),
    (
        "Select the nodes or objects of the object first.",
        "Спершу виділіть вершини або об’єкти майбутнього об’єкта.",
    ),
    (
        "Not a Petri object yet: {problem}.",
        "Ще не Петрі-об’єкт: {problem}.",
    ),
    ("{n} nodes", "вершин: {n}"),
    ("{o} objects", "об’єктів: {o}"),
    ("{o} objects and {n} nodes", "об’єктів: {o}, вершин: {n}"),
    (
        "{path} made of {parts}. Drag its name to move it; double-click the name to fold it.",
        "Створено {path} ({parts}). Тягніть за назву, щоб перемістити; двічі клацніть назву, щоб згорнути.",
    ),
    ("Cannot start: {e}", "Не вдалося почати: {e}"),
    ("Fired {name}.", "Спрацював {name}."),
    (
        "No transition is enabled: the net is dead in this marking.",
        "Немає дозволених переходів: мережа мертва в цьому маркуванні.",
    ),
    (
        "The reversed arc already exists.",
        "Обернена дуга вже існує.",
    ),
    (
        "Reference place added: drag it where it belongs and draw its arcs.",
        "Позицію-посилання додано: перетягніть її на місце й намалюйте її дуги.",
    ),
    (
        "Nothing is firing and nothing is enabled: the net is dead.",
        "Нічого не спрацьовує і нічого не дозволено: мережа мертва.",
    ),
    ("Simulation stopped: {e}", "Імітацію зупинено: {e}"),
    (
        "AI assistants cannot connect: {e}",
        "ШІ-асистенти не можуть під’єднатися: {e}",
    ),
    // Menus.
    ("File", "Файл"),
    ("Open…", "Відкрити…"),
    ("Open Recent", "Нещодавні"),
    ("Clear the list", "Очистити список"),
    ("Save as…", "Зберегти як…"),
    ("Export picture…", "Експорт зображення…"),
    (
        "The net, its objects or templates as SVG or PNG",
        "Мережа, її об’єкти чи шаблони у SVG або PNG",
    ),
    ("Quit", "Вийти"),
    ("Undo", "Скасувати дію"),
    ("Redo", "Повторити дію"),
    ("Delete", "Видалити"),
    ("Find repeats", "Знайти повтори"),
    (
        "Find the parts of the net built as the selected one, and make Petri objects of them",
        "Знайти частини мережі, побудовані так само, як виділена, і зробити з них Петрі-об’єкти",
    ),
    (
        "Open the net first: repeats are looked for there.",
        "Спершу відкрийте мережу: повтори шукаються в ній.",
    ),
    (
        "Select nodes that are in no Petri object yet.",
        "Виділіть вершини, які ще не належать жодному Петрі-об’єкту.",
    ),
    (
        "Select one part of the net first: its transitions with their places.",
        "Спершу виділіть одну частину мережі: її переходи з їхніми позиціями.",
    ),
    (
        "The selected nodes are not connected with each other.",
        "Виділені вершини не з’єднані між собою.",
    ),
    ("Repeats", "Повтори"),
    ("{count} the same", "однакових: {count}"),
    (
        "Nothing else in the net is built like this.",
        "Нічого іншого, побудованого так само, в мережі немає.",
    ),
    (
        "What the template is called; its objects have a number after it",
        "Назва шаблону; у його об’єктів після неї стоїть номер",
    ),
    ("What you selected", "Те, що ви виділили"),
    (
        "Each object has its own: {list}.",
        "У кожного об’єкта своє: {list}.",
    ),
    (
        "Places you did not select (dashed) stay outside; the objects get reference places for them.",
        "Позиції, яких ви не виділили (пунктир), залишаються зовні; об’єкти отримують на них позиції-посилання.",
    ),
    (
        "A place in several parts goes into one object; the others, and the rest of the net, get reference places for it.",
        "Позиція, спільна для кількох частин, потрапляє в один об’єкт; інші об’єкти й решта мережі отримують на неї позиції-посилання.",
    ),
    ("Make objects ({ticked})", "Створити об’єкти ({ticked})"),
    (
        "{count} objects made, instances of the template {name}. The net works as before.",
        "Створено об’єктів: {count}, екземпляри шаблону {name}. Мережа працює як раніше.",
    ),
    ("{name}: delay", "{name}: затримка"),
    ("{name}: priority", "{name}: пріоритет"),
    ("{name}: channels", "{name}: канали"),
    ("{name}: tokens", "{name}: маркери"),
    ("{a} → {b}: weight", "{a} → {b}: вага"),
    ("Make Petri object", "Створити Петрі-об’єкт"),
    (
        "Put the selected nodes into a new Petri object",
        "Помістити виділені вершини в новий Петрі-об’єкт",
    ),
    ("Arrange net", "Упорядкувати мережу"),
    ("Arrange selection", "Упорядкувати виділене"),
    (
        "Lay the nodes out left to right along the flow, on the grid; Petri objects as whole blocks. With a selection, only the selected nodes and objects. Undo puts them back.",
        "Розкласти вершини зліва направо за потоком, по сітці; Петрі-об’єкти цілими блоками. Якщо щось виділено, то лише виділені вершини й об’єкти. Скасування поверне їх на місце.",
    ),
    ("View", "Вигляд"),
    ("Fit net to window", "Умістити мережу у вікно"),
    ("Go to the origin", "До початку координат"),
    (
        "The origin of the grid to the middle of the canvas",
        "Початок сітки в середину полотна",
    ),
    ("Zoom 100%", "Масштаб 100%"),
    (
        "Show zero delays and priorities",
        "Показувати нульові затримки й пріоритети",
    ),
    (
        "Under each transition, also d = 0 and p = 0 (hidden by default)",
        "Під кожним переходом також d = 0 і p = 0 (типово приховано)",
    ),
    (
        "Show links between Petri objects",
        "Показувати зв’язки між Петрі-об’єктами",
    ),
    (
        "A dashed line from every reference place to the place it stands for; otherwise only for the selected or hovered one",
        "Пунктирна лінія від кожної позиції-посилання до позиції, яку вона представляє; інакше лише для виділеної або тієї, на яку наведено вказівник",
    ),
    (
        "Show every token move in a run",
        "Показувати кожен рух маркерів під час запуску",
    ),
    (
        "At a set speed the run stops for a moment where firings end, so the tokens they put out show in the places even when another firing takes them at once. Off: a plain run, shown as it is at each frame",
        "За заданої швидкості запуск на мить зупиняється там, де завершуються спрацювання, тож видно маркери, які вони поклали в позиції, навіть якщо інше спрацювання одразу їх забирає. Вимкнено: звичайний запуск, показаний таким, яким він є в кожному кадрі",
    ),
    ("Theme", "Тема"),
    ("All colours together", "Усі кольори разом"),
    ("Large numbers of tokens", "Великі кількості маркерів"),
    ("Suffixes", "Суфікси"),
    ("Scientific", "Наукова"),
    ("Engineering", "Інженерна"),
    (
        "K thousand, M million, B billion, T trillion, Qa quadrillion (1e15), Qi quintillion (1e18)",
        "K тисяча, M мільйон, B мільярд, T трильйон, Qa квадрильйон (1e15), Qi квінтильйон (1e18)",
    ),
    (
        "One digit before the point, then any power of ten: 250 000 is 2.5e5",
        "Одна цифра до крапки, далі будь-який степінь десяти: 250 000 — це 2.5e5",
    ),
    (
        "One to three digits before the point, then a power of ten divisible by three: 250 000 is 250e3",
        "Від однієї до трьох цифр до крапки, далі степінь десяти, кратний трьом: 250 000 — це 250e3",
    ),
    ("Light", "Світла"),
    ("Dark", "Темна"),
    ("As in the system", "Як у системі"),
    // Language.
    ("Help", "Довідка"),
    // Views.
    ("Add this view. {hint}.", "Додати цей вигляд. {hint}."),
    ("Remove this view", "Прибрати цей вигляд"),
    ("Take layout from Objects", "Взяти розкладку з «Об’єктів»"),
    ("Take layout from Folded", "Взяти розкладку зі «Згорнуто»"),
    (
        "The boxes lie as the objects do, in line and closer together.",
        "Блоки стоять так само, як об’єкти, але рівно й ближче один до одного.",
    ),
    (
        "Each object opens where its box is; all spread so that frames stay apart.",
        "Кожен об’єкт розкривається на місці свого блока; усе розсувається, щоб рамки не накладалися.",
    ),
    (
        "Each object keeps its shape; the room between them goes.",
        "Кожен об’єкт зберігає форму; порожнє місце між ними зникає.",
    ),
    (
        "{hint} Lines bent by hand in this view are straightened. Undo puts it back.",
        "{hint} Лінії, зігнуті вручну в цьому вигляді, випрямляються. Скасування поверне як було.",
    ),
    (
        "In Edit, for a net with Petri objects that has both views",
        "У режимі редагування, для мережі з Петрі-об’єктами, що має обидва вигляди",
    ),
    (
        "Layout taken (Ctrl+Z puts it back).",
        "Розкладку взято (Ctrl+Z поверне як було).",
    ),
    (
        "Its layout goes; the net stays as it is. Undo brings it back.",
        "Зникне його розкладка, сама мережа не зміниться. Скасування поверне його.",
    ),
    (
        "A net has at least one view, and one with Petri objects or their folded view has the view of the objects",
        "У мережі є щонайменше один вигляд, а якщо в ній є Петрі-об’єкти чи їхній згорнутий вигляд, то й вигляд об’єктів",
    ),
    (
        "This is a Petri net: add the Objects view (＋ at the top) to make Petri objects",
        "Це мережа Петрі: щоб створювати Петрі-об’єкти, додайте вигляд «Об’єкти» (＋ угорі)",
    ),
    (
        "The document has no such view: add it with ＋ at the top of the window",
        "У документі немає такого вигляду: додайте його кнопкою ＋ угорі вікна",
    ),
    ("Documents and views", "Документи й вигляди"),
    (
        "A new document is a Petri net or a Petri-object model and starts with that one view. ＋ \
         beside the views at the top adds another: Petri net, Objects or, for objects, Folded. \
         It starts from what is shown and then keeps its own layout. \
         Right click on a view → Take layout from… lays it out from another one: the folded boxes \
         as the objects lie, the objects as their boxes lie, the net as the objects lie. \
         The same menu removes it. Pictures are exported only of the views a document has.",
        "Новий документ — це мережа Петрі або Петрі-об’єктна модель, і спершу в ньому один такий \
         вигляд. ＋ поруч із виглядами вгорі додає інший: «Мережа Петрі», «Об’єкти» або, для \
         об’єктів, «Згорнуто». Він починається з того, що показано, а далі має власну розкладку. \
         Права кнопка на вигляді → «Взяти розкладку з…» розставляє його за іншим: згорнуті блоки — \
         як об’єкти, об’єкти — як їхні блоки, мережу — як об’єкти. Там само вигляд можна прибрати. Експортувати можна лише ті \
         вигляди, які є в документі.",
    ),
    // Saving a model with nodes in no object.
    (
        "Not everything is in Petri objects",
        "Не все належить Петрі-об’єктам",
    ),
    (
        "In a Petri-object model every place and transition belongs to an object. In none are:",
        "У Петрі-об’єктній моделі кожна позиція й кожен перехід належать об’єкту. Поза об’єктами:",
    ),
    ("and {n} more", "і ще {n}"),
    (
        "In no Petri object: {names}. Click to select them",
        "Поза Петрі-об’єктами: {names}. Клацніть, щоб виділити їх",
    ),
    ("Show them", "Показати їх"),
    (
        "Select them, to put them into objects (Ctrl+G)",
        "Виділити їх, щоб помістити в об’єкти (Ctrl+G)",
    ),
    ("Save as a draft", "Зберегти чернетку"),
    (
        "Save it as it is, to finish it later",
        "Зберегти як є, щоб закінчити пізніше",
    ),
    (
        "Selected: what is in no Petri object. Ctrl+G puts it into a new one.",
        "Виділено те, що не належить жодному Петрі-об’єкту. Ctrl+G помістить це в новий.",
    ),
    // The window of a new document.
    ("New document", "Новий документ"),
    ("New…", "Створити…"),
    ("Petri-object model", "Петрі-об’єктна модель"),
    (
        "Places, transitions and arcs in one drawing.",
        "Позиції, переходи й дуги на одному рисунку.",
    ),
    (
        "Petri objects joined by shared places, with templates.",
        "Петрі-об’єкти зі спільними позиціями та шаблони.",
    ),
    ("Recent", "Нещодавні"),
    ("Open file", "Відкрити файл"),
    (
        "Files you open will be here.",
        "Тут будуть файли, які ви відкривали.",
    ),
    ("Create", "Створити"),
    (
        "The net the model stands for: no objects, references drawn as their places",
        "Мережа, яку задає модель: без об’єктів, посилання намальовані як їхні позиції",
    ),
    ("Objects", "Об’єкти"),
    (
        "The Petri objects with their contents",
        "Петрі-об’єкти з їхнім вмістом",
    ),
    ("Folded", "Згорнуто"),
    (
        "The Petri objects folded into boxes",
        "Петрі-об’єкти, згорнуті в блоки",
    ),
    (
        "{hint}. Each view keeps its own layout.",
        "{hint}. Кожен вигляд має власне розташування.",
    ),
    // Running.
    ("Step", "Крок"),
    (
        "Fire the most preferred enabled transition",
        "Запустити найпріоритетніший дозволений перехід",
    ),
    ("Reset", "Скинути"),
    (
        "Back to the initial marking",
        "Назад до початкового маркування",
    ),
    ("Fired: {fired}", "Спрацювань: {fired}"),
    ("Pause", "Пауза"),
    (
        "Pause the run; Run goes on from here",
        "Призупинити; Запуск продовжить звідси",
    ),
    ("Run", "Запуск"),
    ("Go on to the end time", "Продовжити до кінцевого часу"),
    (
        "Do the next single thing: one firing starts or ends",
        "Зробити одну наступну подію: починається або завершується одне спрацювання",
    ),
    (
        "Back to time 0 (with the current seed and settings)",
        "Назад до часу 0 (з поточними зерном і налаштуваннями)",
    ),
    ("Marking", "Маркування"),
    ("Enabled", "Дозволені"),
    ("None: the net is dead.", "Немає: мережа мертва."),
    (
        "{a}. {b}  (object {c}, dynamic {dynamic}, static {priority})",
        "{a}. {b}  (об’єкт {c}, динамічний {dynamic}, статичний {priority})",
    ),
    ("Fire this transition", "Запустити цей перехід"),
    (
        "Order: the object's priority, dynamic priority, then static priority.",
        "Порядок: пріоритет об’єкта, динамічний пріоритет, потім статичний.",
    ),
    ("Speed", "Швидкість"),
    ("Max", "Макс."),
    (
        "Model time per real second: 1× is one time unit a second. At Max the run goes as fast as it can.",
        "Модельний час за реальну секунду: 1× це одна одиниця часу на секунду. На «Макс.» запуск іде якнайшвидше.",
    ),
    (
        "Stops: 0.25× 0.5× 1× 2× 3× 5× 10× 100× Max",
        "Позначки: 0.25× 0.5× 1× 2× 3× 5× 10× 100× Макс.",
    ),
    // Properties.
    ("Net", "Мережа"),
    ("General", "Загальне"),
    ("Name", "Назва"),
    (
        "{places} places, {transitions} transitions, {arcs} arcs",
        "Позицій: {places}, переходів: {transitions}, дуг: {arcs}",
    ),
    ("Nothing selected.", "Нічого не виділено."),
    ("Object", "Об’єкт"),
    ("Tokens", "Маркери"),
    ("Initial tokens", "Початкові маркери"),
    (
        "Any count; you can type 250k or 1.5M. On the canvas large counts are shown short: 1.5K, 100M.",
        "Будь-яка кількість; можна ввести 250k або 1.5M. На полотні великі числа скорочено: 1.5K, 100M.",
    ),
    ("Look", "Оформлення"),
    ("Label", "Підпис"),
    (
        "Where the name is drawn; auto avoids arcs and other nodes",
        "Де малювати назву; «авто» оминає дуги та інші вершини",
    ),
    ("Delete place", "Видалити позицію"),
    (
        "Its reference places go with it",
        "Разом із її позиціями-посиланнями",
    ),
    ("Timing", "Час"),
    ("Delay", "Затримка"),
    (
        "How long a firing takes in the timed simulation",
        "Скільки триває спрацювання в імітації в часі",
    ),
    ("Channels", "Канали"),
    (
        "How many firings may be in progress at once in the timed simulation",
        "Скільки спрацювань може тривати одночасно в імітації в часі",
    ),
    ("Choice", "Вибір"),
    ("Priority", "Пріоритет"),
    (
        "Static priority: higher fires first in a conflict",
        "Статичний пріоритет: у конфлікті першим спрацьовує вищий",
    ),
    ("Probability", "Імовірність"),
    (
        "Chance of being chosen among enabled transitions of the same priority, as in PetriObjModelPaint. 1 is an equal share; others are taken in proportion.",
        "Шанс бути вибраним серед дозволених переходів з однаковим пріоритетом, як у PetriObjModelPaint. 1 означає рівну частку; решта береться пропорційно.",
    ),
    ("Orientation", "Орієнтація"),
    (
        "Standing or lying bar in this view (R turns the selected transition)",
        "Вертикальна чи горизонтальна риска в цьому вигляді (R повертає виділений перехід)",
    ),
    ("Vertical", "Вертикально"),
    ("Horizontal", "Горизонтально"),
    ("Delete transition", "Видалити перехід"),
    ("Ends", "Кінці"),
    ("From", "Звідки"),
    ("To", "Куди"),
    ("Weight", "Кратність"),
    (
        "Adds weight × tokens to the transition's priority; negative lowers it. Zero is skipped.",
        "Додає кратність × маркери до пріоритету переходу; від’ємна знижує його. Нуль пропускається.",
    ),
    (
        "Tokens needed (and, for a standard arc, taken).",
        "Скільки маркерів потрібно (а звичайна дуга їх і забирає).",
    ),
    ("Kind", "Вид"),
    (
        "An output arc (transition → place) only puts tokens, so it is always standard. Inhibitor and dynamic-priority arcs read a place before firing: reverse the arc to choose its kind.",
        "Вихідна дуга (перехід → позиція) лише кладе маркери, тому завжди звичайна. Інгібіторна дуга й дуга динамічного пріоритету читають позицію до спрацювання: оберніть дугу, щоб вибрати вид.",
    ),
    ("Reverse arc", "Обернути дугу"),
    (
        "Turn place → transition into transition → place and back (R)",
        "Перетворити позиція → перехід на перехід → позиція і навпаки (R)",
    ),
    ("Delete arc", "Видалити дугу"),
    ("Selection", "Виділення"),
    (
        "Drag one of them to move all. Ctrl+C copies, Ctrl+D duplicates.",
        "Тягніть будь-яку вершину, щоб перемістити всі. Ctrl+C копіює, Ctrl+D дублює.",
    ),
    ("Turn transitions", "Повернути переходи"),
    ("Delete selected", "Видалити виділене"),
    (
        "Put the selected nodes into a new object (Ctrl+G)",
        "Помістити виділені вершини в новий об’єкт (Ctrl+G)",
    ),
    ("Object priorities", "Пріоритети об’єктів"),
    (
        "Of objects competing for a token the one with the higher priority goes first; between equal ones the transitions' own priorities decide.",
        "З об’єктів, що змагаються за маркер, першим іде той, чий пріоритет вищий; за рівних вирішують власні пріоритети переходів.",
    ),
    ("Straighten", "Випрямити"),
    ("Bends", "Згини"),
    ("Take out this bend", "Прибрати цей згин"),
    (
        "Shows this bend on the canvas",
        "Показує цей згин на полотні",
    ),
    ("Bend {i} of {n}", "Згин {i} з {n}"),
    ("Delete bend", "Видалити згин"),
    (
        "Or the key Del; the line itself stays",
        "Або клавіша Del; сама лінія залишиться",
    ),
    ("Align to the grid", "Вирівняти за сіткою"),
    (
        "Moves every bend to the nearest point of the grid",
        "Переміщує кожен згин до найближчої точки сітки",
    ),
    ("Position", "Положення"),
    ("Centre", "Центр"),
    (
        "In this view; the lines of the grid are 20 apart",
        "У цьому вигляді; лінії сітки йдуть через 20",
    ),
    ("Colour", "Колір"),
    ("Line", "Лінія"),
    ("Layer", "Шар"),
    (
        "Where lines cross, the arc of the higher layer is drawn over the other",
        "Де лінії перетинаються, дуга з вищого шару малюється поверх іншої",
    ),
    ("To front", "Наперед"),
    ("To back", "Назад"),
    ("Over all the other arcs", "Поверх усіх інших дуг"),
    ("Under all the other arcs", "Під усіма іншими дугами"),
    ("Bring to front", "На передній план"),
    ("Send to back", "На задній план"),
    ("Colour of arcs", "Колір дуг"),
    ("Colour of links", "Колір зв'язків"),
    ("Links", "Зв'язки"),
    ("Arcs", "Дуги"),
    (
        "The usual colour of links: blue",
        "Звичайний колір зв'язків: блакитний",
    ),
    ("Crossings of arcs", "Перетини дуг"),
    ("Crossings of links", "Перетини зв'язків"),
    (
        "Where a dashed line between Petri objects crosses another or an arc",
        "Де пунктирна лінія між Петрі-об'єктами перетинає іншу або дугу",
    ),
    ("All", "Усі"),
    ("Incoming", "Вхідні"),
    ("Outgoing", "Вихідні"),
    ("Incoming and outgoing alike", "Вхідні та вихідні однаково"),
    (
        "Off: a colour for the arcs into this node and another for those out of it",
        "Вимкнено: один колір для дуг, що входять у цю вершину, інший для тих, що виходять",
    ),
    ("Different", "Різні"),
    ("Default", "Типовий"),
    (
        "The colour of the drawing: black, or light in the dark theme",
        "Колір креслення: чорний, а в темній темі світлий",
    ),
    ("Greys", "Сірі"),
    ("Palette", "Палітра"),
    (
        "Six hexadecimal digits: #rrggbb",
        "Шість шістнадцяткових цифр: #rrggbb",
    ),
    ("Crossing lines", "Перетин ліній"),
    ("Hop over", "Стрибок"),
    ("Dot", "Точка"),
    ("Hollow dot", "Порожня точка"),
    ("Crossing", "Перетин"),
    ("Of {n} lines", "Ліній: {n}"),
    ("How it is drawn", "Як малюється"),
    ("As the others ({name})", "Як інші ({name})"),
    (
        "As chosen for all crossings in the menu View",
        "Як вибрано для всіх перетинів у меню «Вигляд»",
    ),
    ("Drawn over", "Малюється поверх"),
    ("Bend", "Згин"),
    ("With the other lines", "Разом з іншими лініями"),
    (
        "Other lines bend at the same point: their bends go along. Off: this line's alone",
        "Інші лінії згинаються в тій самій точці: їхні згини рухаються разом. Вимкнено: лише згин цієї лінії",
    ),
    ("Bend here too:", "Тут також згинаються:"),
    (
        "Selects this line and its bend here",
        "Вибирає цю лінію та її згин тут",
    ),
    ("As the others", "Як інші"),
    ("Size", "Розмір"),
    (
        "The size chosen for all crossings in the menu View",
        "Розмір, вибраний для всіх перетинів у меню «Вигляд»",
    ),
    (
        "Of dots, hollow dots and crosses, across",
        "Точок, порожніх точок і хрестиків, упоперек",
    ),
    ("link {name}", "зв'язок {name}"),
    ("Cross", "Хрестик"),
    (
        "A hollow dot where the lines cross",
        "Порожня точка там, де лінії перетинаються",
    ),
    (
        "A small cross where the lines cross",
        "Маленький хрестик там, де лінії перетинаються",
    ),
    ("Plain", "Без позначки"),
    (
        "One line goes over the other in a small arc",
        "Одна лінія переходить над іншою малою дужкою",
    ),
    (
        "A dot where the lines cross",
        "Точка там, де лінії перетинаються",
    ),
    ("The lines just cross", "Лінії просто перетинаються"),
    ("Take out all bends", "Прибрати всі згини"),
    (
        "Drag the arc to bend it; drag a bend to move it, click it to type its place, Del takes it out.",
        "Потягніть дугу, щоб зігнути; тягніть згин, щоб перемістити, клацніть його, щоб вписати положення, Del прибирає його.",
    ),
    ("Link", "Зв’язок"),
    ("Goes to", "Веде до"),
    (
        "All these places are one place with one marking: choose which of them the line is drawn to. You can also drag the line's end there",
        "Усі ці позиції є однією позицією з одним маркуванням: виберіть, до якої з них вести лінію. Можна також перетягнути туди кінець лінії",
    ),
    ("Reset ends", "Скинути кінці"),
    ("Box size", "Розмір блока"),
    ("Automatic", "Автоматично"),
    (
        "Let the program choose the size of the box",
        "Нехай розмір блока вибирає програма",
    ),
    (
        "Drag an edge or a corner of the selected box to stretch it. It gets no smaller than the names of its ports need",
        "Потягніть край або кут виділеного блока, щоб розтягнути його. Меншим, ніж потрібно назвам його виходів, він не стане",
    ),
    ("Drag an edge or a corner", "Тягнути край або кут"),
    (
        "Stretch the box of the selected folded object",
        "Розтягнути блок виділеного згорнутого об’єкта",
    ),
    (
        "Let the program choose where the line leaves the boxes",
        "Нехай програма сама вибере, де лінія виходить із блоків",
    ),
    (
        "Drag the line to bend it; drag a bend to move it, double-click it to take it out. Drag an end along a folded object's box to give the line an output of its own.",
        "Потягніть лінію, щоб зігнути; тягніть згин, щоб перемістити, двічі клацніть його, щоб прибрати. Тягніть кінець уздовж блока згорнутого об’єкта, щоб дати лінії власний вихід.",
    ),
    ("Reference place", "Позиція-посилання"),
    (
        "What it is called in its object. Leave it empty to call it as the place it stands for",
        "Як вона називається у своєму об’єкті. Залиште порожнім, щоб називалася як позиція, яку вона представляє",
    ),
    ("Stands for", "Представляє"),
    (
        "It shares the tokens of this place. In an instance of a template, each instance keeps its own choice of an outside place",
        "Має спільні маркери з цією позицією. Кожен екземпляр шаблону сам вибирає свою зовнішню позицію",
    ),
    (
        "Its tokens are those of the place it stands for: change them there.",
        "Її маркери належать позиції, яку вона представляє: змінюйте їх там.",
    ),
    ("Select the place", "Виділити позицію"),
    ("Delete reference", "Видалити посилання"),
    ("Use in", "Використати в"),
    (
        "Adds a reference place to that object: it shares this place's tokens",
        "Додає до того об’єкта позицію-посилання: у неї спільні маркери з цією позицією",
    ),
    ("another object…", "інший об’єкт…"),
    ("Petri object", "Петрі-об’єкт"),
    ("Delete link", "Видалити зв’язок"),
    (
        "The two places are no longer one: the reference place becomes a place of its own, without tokens",
        "Дві позиції більше не є однією: позиція-посилання стає окремою позицією без маркерів",
    ),
    (
        "This link is made in the template: delete it there",
        "Цей зв’язок створено в шаблоні: видаліть його там",
    ),
    (
        "The link to {name} is made in the template: delete it there.",
        "Зв’язок із {name} створено в шаблоні: видаліть його там.",
    ),
    (
        "Link deleted: {name} is a place of its own now.",
        "Зв’язок видалено: {name} тепер окрема позиція.",
    ),
    ("Inside", "Усередині"),
    ("Count", "Кількість"),
    (
        "How many of this object there are. A run has as many copies of it, each with its own tokens and random delays",
        "Скільки таких об’єктів є. В імітації буде стільки ж його копій, кожна зі своїми маркерами й випадковими затримками",
    ),
    (
        "The copies are alike. A place shared with other objects is one for all of them.",
        "Копії однакові. Спільна з іншими об’єктами позиція одна на всіх.",
    ),
    (
        "Each copy has its own: {list}. The panel and the canvas show the first copy.",
        "У кожної копії свої: {list}. Панель і схема показують першу копію.",
    ),
    ("Differences between copies…", "Відмінності копій…"),
    (
        "A table of the copies: values of parameters and outside places that each has of its own",
        "Таблиця копій: власні значення параметрів і позиції поза об’єктом у кожної",
    ),
    ("Copies of {name}", "Копії {name}"),
    (
        "Nothing can differ yet: copies differ in the parameters of a template (make one of this object) and in the places of other objects it is connected to.",
        "Поки що немає чим відрізнятися: копії різняться параметрами шаблону (створіть його з цього об’єкта) і позиціями інших об’єктів, з якими він з’єднаний.",
    ),
    (
        "What differs between the copies:",
        "Чим відрізняються копії:",
    ),
    ("list: 2; 3.5; 4", "список: 2; 3,5; 4"),
    (
        "Values of all the copies at once, one after another: numbers (of a delay, its mean) or names of model parameters",
        "Значення всіх копій одразу, одне за одним: числа (для затримки — її середнє) або назви параметрів моделі",
    ),
    ("In turn", "По черзі"),
    (
        "One place for all the copies of an object ×N (a common buffer, a common counter). Without it each copy has such a place of its own",
        "Одна позиція на всі копії об’єкта ×N (спільний буфер, спільний лічильник). Без позначки в кожної копії така позиція своя",
    ),
    ("Shared", "Спільна"),
    ("by all the copies", "для всіх копій"),
    ("Shared by all the copies", "Спільна для всіх копій"),
    (
        "The value of this model parameter",
        "Значення цього параметра моделі",
    ),
    (
        "From the first copy's place on, the places numbered like it, going round: Output 2, Output 3, Output 1",
        "Від позиції першої копії далі — позиції з такими самими назвами й номерами, по колу: Вихід 2, Вихід 3, Вихід 1",
    ),
    (
        "The token game plays one copy of each object; the simulation runs them all.",
        "У грі маркерів діє по одній копії кожного об’єкта, а в імітації — усі.",
    ),
    (
        "The object it lies in. Nesting groups objects; it does not change the firing rules: each object keeps its own priority",
        "Об’єкт, у якому він лежить. Вкладеність групує об’єкти й не змінює правил спрацювання: кожен об’єкт зберігає власний пріоритет",
    ),
    (
        "When transitions of different objects compete for a token, the object with the higher priority goes first; then the transitions' own priorities decide",
        "Коли переходи різних об’єктів змагаються за маркер, першим іде об’єкт із вищим пріоритетом; потім вирішують власні пріоритети переходів",
    ),
    (
        "Draw it as one box (double-click its name to switch)",
        "Малювати одним блоком (подвійне клацання назви перемикає)",
    ),
    (", 1 object inside", ", об’єктів усередині: 1"),
    (", {n} objects inside", ", об’єктів усередині: {n}"),
    (
        "{places} places, {a} transitions{inner}",
        "Позицій: {places}, переходів: {a}{inner}",
    ),
    ("Duplicate", "Дублювати"),
    (
        "A copy beside it; references to other objects' places stay",
        "Копія поруч; посилання на позиції інших об’єктів залишаються",
    ),
    ("Ungroup", "Розгрупувати"),
    (
        "Remove the object but keep its nodes and the objects inside it, now in the object around it",
        "Прибрати об’єкт, але залишити його вершини й вкладені об’єкти в об’єкті навколо нього",
    ),
    (
        "Delete the object with its nodes and the objects inside it",
        "Видалити об’єкт разом із вершинами та вкладеними об’єктами",
    ),
    ("none (top level)", "немає (верхній рівень)"),
    ("none", "немає"),
    ("Model parameter", "Параметр моделі"),
    (
        "Automatic: the side not covered by arcs or other nodes",
        "Автоматично: бік, не закритий дугами чи іншими вершинами",
    ),
    ("Above", "Угорі"),
    ("Above right", "Угорі праворуч"),
    ("Right", "Праворуч"),
    ("Below right", "Унизу праворуч"),
    ("Below", "Унизу"),
    ("Below left", "Унизу ліворуч"),
    ("Left", "Ліворуч"),
    ("Above left", "Угорі ліворуч"),
    // Canvas.
    (
        "Empty net. Choose Place (P) or Transition (T) and click here.",
        "Порожня мережа. Виберіть Позицію (P) або Перехід (T) і клацніть тут.",
    ),
    ("Arrange", "Упорядкувати"),
    (
        "Lay the nodes out along the flow, on the grid (Ctrl+L); with a selection, only the selected ones",
        "Розкласти вершини за потоком, по сітці (Ctrl+L); якщо щось виділено, то лише виділене",
    ),
    (
        "The origin of the grid to the middle of the canvas (H)",
        "Початок сітки в середину полотна (H)",
    ),
    (
        "Fit the net to the window (F)",
        "Умістити мережу у вікно (F)",
    ),
    (
        "Put the selected nodes and objects into a new Petri object",
        "Помістити виділені вершини й об’єкти в новий Петрі-об’єкт",
    ),
    ("Copy", "Копіювати"),
    ("Select all", "Виділити все"),
    (
        "Select nodes to copy: arcs are copied together with both their ends.",
        "Виділіть вершини для копіювання: дуги копіюються разом з обома кінцями.",
    ),
    (
        "Copied {nodes} nodes and {a} arcs.",
        "Скопійовано вершин: {nodes}, дуг: {a}.",
    ),
    ("Could not copy: {e}", "Не вдалося скопіювати: {e}"),
    (
        "The clipboard holds no part of a net.",
        "У буфері обміну немає частини мережі.",
    ),
    ("Cannot paste: {e}", "Не вдалося вставити: {e}"),
    (
        "This end is the reference place itself: drag the other end of the line.",
        "Цей кінець і є позицією-посиланням: тягніть інший кінець лінії.",
    ),
    (
        "The line now goes to {name}.",
        "Лінія тепер веде до {name}.",
    ),
    (
        "A folded object's port links to places. Unfold the object to draw arcs.",
        "Точка згорнутого об’єкта з’єднується з позиціями. Розгорніть об’єкт, щоб малювати дуги.",
    ),
    (
        "Output arcs are always standard, so a standard arc was drawn.",
        "Вихідні дуги завжди звичайні, тому намальовано звичайну дугу.",
    ),
    (
        "The arc was there already: its weight is now {weight}.",
        "Така дуга вже була: тепер її кратність {weight}.",
    ),
    (
        "An arc joins a place and a transition.",
        "Дуга з’єднує позицію та перехід.",
    ),
    (
        "The input is connected to {name}.",
        "Вхід під’єднано до {name}.",
    ),
    (
        "The reference place now stands for {name}.",
        "Позиція-посилання тепер представляє {name}.",
    ),
    (
        "Linked: this place now stands for {name}, one place with one marking; each keeps its name.",
        "З’єднано: ця позиція тепер представляє {name}, це одна позиція з одним маркуванням; кожна зберігає свою назву.",
    ),
    (
        "The line of {from} now goes to {name}.",
        "Лінія від {from} тепер веде до {name}.",
    ),
    (
        "These places are linked already.",
        "Ці позиції вже з’єднано.",
    ),
    (
        "An arc joins a place and a transition. Places link only between different objects: draw the line from a place of one object to a place of another.",
        "Дуга з’єднує позицію та перехід. Позиції з’єднуються лише між різними об’єктами: проведіть лінію від позиції одного об’єкта до позиції іншого.",
    ),
    (
        "Both places have tokens: a linked place has one marking. Leave tokens in only one of them, then draw the line again.",
        "В обох позиціях є маркери, а з’єднані позиції мають одне маркування. Залиште маркери лише в одній і проведіть лінію знову.",
    ),
    (
        "{place_name} is now an input of template {name}: in {object} it stands for {a}. Other instances keep it as a place of their own until connected.",
        "{place_name} тепер вхід шаблону {name}: у {object} вона представляє {a}. Для інших екземплярів це власна позиція, доки її не під’єднають.",
    ),
    ("{name} is not enabled.", "{name} не дозволений."),
    // Parameters of the model.
    ("Parameters", "Параметри"),
    ("Parameters ({a})", "Параметри ({a})"),
    (
        "Named numbers of the model. Bind a field to one (the gear beside tokens, delay, priority, probability, channels or weight) and it takes the parameter's value.",
        "Іменовані числа моделі. Прив’яжіть до параметра поле (шестерня біля маркерів, затримки, пріоритету, ймовірності, каналів або кратності), і воно набуде його значення.",
    ),
    ("Value", "Значення"),
    ("Used", "Ужито"),
    (
        "Give every parameter a name of its own",
        "Дайте кожному параметру власну назву",
    ),
    (
        "Renaming keeps the fields bound to it",
        "Після перейменування поля залишаються прив’язаними",
    ),
    (
        "Nodes and arcs with a field bound to it",
        "Вершини й дуги, поле яких прив’язано до нього",
    ),
    ("Remove", "Прибрати"),
    (
        "Remove; its fields keep the value",
        "Прибрати; його поля збережуть значення",
    ),
    ("＋ parameter", "＋ параметр"),
    (
        "Bind to a parameter of the model: the field takes its value",
        "Прив’язати до параметра моделі: поле набуде його значення",
    ),
    ("Own value", "Власне значення"),
    ("starts", "починається"),
    ("ends", "завершується"),
    ("is interrupted", "переривається"),
    ("Until", "До"),
    ("Model time to run to", "Модельний час, до якого виконувати"),
    ("Warm-up", "Розгін"),
    (
        "Statistics are kept only after this time",
        "Статистика збирається лише після цього часу",
    ),
    ("Seed", "Зерно"),
    (
        "The same seed repeats the same run",
        "Те саме зерно повторює той самий запуск",
    ),
    (
        "Run goes to the end time; Step goes from one event to the next. Delays are set on transitions in Edit mode.",
        "Запуск іде до кінцевого часу; Крок переходить від події до події. Затримки задають на переходах у режимі редагування.",
    ),
    ("Time {time}", "Час {time}"),
    ("Stopped: {reason}.", "Зупинено: {reason}."),
    (
        "Reset to start again after changing the net.",
        "Скиньте, щоб почати знову після змін у мережі.",
    ),
    (
        "Statistics over {period} time units",
        "Статистика за {period} одиниць часу",
    ),
    ("Places", "Позиції"),
    (
        "Of an object ×N a row is for all its copies together; the one below it is for one copy: the mean and, in brackets, the least and the most.",
        "Для об’єкта ×N рядок показує всі копії разом, а рядок під ним — одну копію: середнє, а в дужках найменше й найбільше.",
    ),
    ("one copy", "одна копія"),
    // The code of an object.
    (
        "File → Code (also in the menu of the canvas) shows the function in Rust that builds the selected Petri object with petri-core, the library of this program: its places, transitions, input and output arcs. Places it shares with other objects and the parameters are its arguments. With nothing selected it is the function of the whole net.",
        "Файл → Код (також у меню полотна) показує функцію мовою Rust, що будує виділений петрі-об’єкт за допомогою petri-core, бібліотеки цієї програми: його позиції, переходи, вхідні та вихідні дуги. Позиції, спільні з іншими об’єктами, і параметри є її аргументами. Якщо нічого не виділено, це функція всієї мережі.",
    ),
    ("Code", "Код"),
    (
        "The function in Rust that builds the selected object, or the whole net",
        "Функція мовою Rust, що будує виділений об’єкт або всю мережу",
    ),
    ("The whole net", "Уся мережа"),
    (
        "Rust, for {library}, the library of this program.",
        "Rust, для {library}, бібліотеки цієї програми.",
    ),
    ("The code is copied.", "Код скопійовано."),
    // Winding to a condition.
    ("Wind to a condition", "Промотати до умови"),
    (
        "Runs at full speed and stops as soon as the condition comes true: tokens in places, firings of transitions ended or in progress, the time. States that last no time count too. Wind again to go to the next time it comes true",
        "Іде на повній швидкості й зупиняється, щойно умова справдиться: маркери в позиціях, завершені й поточні спрацювання переходів, час. Стани, що не тривають у часі, теж ураховуються. Промотайте ще раз, щоб перейти до наступного разу, коли вона справдиться",
    ),
    ("Time", "Час"),
    ("Stop when", "Зупинити, коли"),
    ("all are true", "справджуються всі"),
    ("any is true", "справджується будь-яка"),
    ("Choose…", "Виберіть…"),
    ("Tokens in a place", "Маркери в позиції"),
    (
        "Compare with another place or transition, not with a number",
        "Порівняти з іншою позицією чи переходом, а не з числом",
    ),
    ("{name}: ended", "{name}: завершено"),
    ("{name}: in progress", "{name}: триває"),
    ("Firings in progress", "Поточні спрацювання"),
    ("Ended firings", "Завершені спрацювання"),
    ("Compare with a number", "Порівняти з числом"),
    ("True now", "Зараз справджується"),
    ("Not true now", "Зараз не справджується"),
    ("+ Condition", "+ Умова"),
    ("+ Group", "+ Група"),
    (
        "Conditions in brackets, joined in the other way: A and (B or C)",
        "Умови в дужках, поєднані інакше: А і (Б або В)",
    ),
    ("Wind", "Промотати"),
    (
        "On from here until the condition comes true",
        "Далі звідси, доки умова не справдиться",
    ),
    (
        "Choose what to compare in every row first",
        "Спершу виберіть, що порівнювати, у кожному рядку",
    ),
    (
        "The condition came true at time {time}",
        "Умова справдилася в момент {time}",
    ),
    (
        "The condition did not come true until time {end}",
        "Умова не справдилася до моменту {end}",
    ),
    // The reachability tree.
    ("Reachability tree", "Дерево досяжності"),
    (
        "All markings the net can come to from the initial one, and by which transitions",
        "Усі маркування, до яких мережа може прийти з початкового, і якими переходами",
    ),
    (
        "No reachability tree: {e}",
        "Дерево досяжності не побудовано: {e}",
    ),
    ("Back to the net", "До мережі"),
    ("With priorities", "З пріоритетами"),
    (
        "On: where transitions compete for tokens, only the ones with the highest priority fire. Off: every enabled one may fire. Delays, channels and probabilities do not count",
        "Увімкнено: коли переходи змагаються за маркери, спрацьовують лише ті, що мають найвищий пріоритет. Вимкнено: може спрацювати кожен дозволений. Затримки, канали й імовірності не враховуються",
    ),
    (
        "Copies of an object ×N are alike: only how many are in a state counts, not which. Their tokens are given together",
        "Копії об’єкта ×N однакові: важливо лише, скільки їх у певному стані, а не які саме. Їхні маркери подано разом",
    ),
    (
        "With inhibitor arcs or priorities a place without bounds cannot be told (ω), so the tree may have no end",
        "З інгібіторними дугами чи пріоритетами необмежену позицію (ω) визначити не можна, тож дерево може не мати кінця",
    ),
    (
        "Click a state with a plus to see the states after it, again to fold them. A dashed one was seen before: a click goes there. Red: a dead end. Ctrl+scroll zooms, F fits, Esc closes.",
        "Клацніть стан із плюсом, щоб побачити наступні стани, ще раз — щоб згорнути. Пунктирний уже траплявся: клацання веде до нього. Червоний — глухий кут. Ctrl+коліщатко — масштаб, F — умістити, Esc — закрити.",
    ),
    (
        "Fit the tree to the window (F)",
        "Умістити дерево у вікно (F)",
    ),
    ("states: {states}", "станів: {states}"),
    ("dead ends: {dead}", "глухих кутів: {dead}"),
    ("So far: {parts}", "Поки що: {parts}"),
    ("The whole tree: {parts}", "Усе дерево: {parts}"),
    ("at most {most} in a place", "щонайбільше {most} у позиції"),
    ("unbounded: {places}", "необмежені: {places}"),
    ("never fire: {names}", "ніколи не спрацьовують: {names}"),
    ("After {name}", "Після {name}"),
    (
        "After {name}, in any of {copies} copies",
        "Після {name} у будь-якій із {copies} копій",
    ),
    (
        "Click: show the states after it",
        "Клацання: показати наступні стани",
    ),
    (
        "Click: fold what is after it",
        "Клацання: згорнути наступні",
    ),
    (
        "A dead end: nothing can fire",
        "Глухий кут: ніщо не може спрацювати",
    ),
    (
        "Seen before. Click: go to where it is first",
        "Уже траплявся. Клацання: перейти до першого",
    ),
    (
        "View → Reachability tree (Ctrl+T) shows, over the whole window, the markings the net can come to and the transitions between them. A plus opens the states after one, a click on an open one folds them. A dashed state was seen before (a click goes there), a red one is a dead end, ω is any number of tokens. Time does not count; With priorities lets only the most preferred of competing transitions fire.",
        "Вигляд → Дерево досяжності (Ctrl+T) показує на все вікно маркування, до яких може прийти мережа, і переходи між ними. Плюс відкриває наступні стани, клацання по відкритому їх згортає. Пунктирний стан уже траплявся (клацання веде до нього), червоний — глухий кут, ω — будь-яка кількість маркерів. Час не враховується; «З пріоритетами» дозволяє спрацювати лише найпріоритетнішому з переходів, що змагаються.",
    ),
    ("copy {n}", "копія {n}"),
    ("of {count}", "з {count}"),
    ("Copy on the canvas", "Копія на схемі"),
    (
        "Of an object ×N the canvas shows one copy, as in Edit mode: its own tokens and firings. The run has them all",
        "З об’єкта ×N на схемі показано одну копію, як і в режимі редагування: її власні маркери й спрацювання. В імітації працюють усі",
    ),
    ("Now", "Зараз"),
    ("Mean", "Сер."),
    ("Transitions", "Переходи"),
    ("Busy", "Зайнято"),
    (
        "Mean number of firings in progress; with one channel, the share of the time it was firing",
        "Середня кількість спрацювань, що тривають; з одним каналом це частка часу, коли він спрацьовував",
    ),
    ("Ended", "Завершено"),
    ("Interrupted", "Перервано"),
    (
        "Trace (last {TRACE_LIMIT})",
        "Журнал (останні {TRACE_LIMIT})",
    ),
    ("value", "значення"),
    ("mean", "середнє"),
    ("± spread", "± розкид"),
    ("deviation", "відхилення"),
    ("phases", "фази"),
    (
        "The shape k: k exponential phases one after another. 1 is the exponential law; more phases, less spread.",
        "Параметр форми k: k експоненційних фаз одна за одною. 1 це експоненційний закон; що більше фаз, то менший розкид.",
    ),
    (
        "Values and probabilities must not decrease; probabilities go from 0 to 1.",
        "Значення та ймовірності не мають спадати; ймовірності йдуть від 0 до 1.",
    ),
    ("P(d ≤ value)", "P(d ≤ значення)"),
    ("Remove the point", "Прибрати точку"),
    ("＋ point", "＋ точка"),
    (
        "Puts back a missing end (probability 0 or 1), or else a point halfway across the widest step of probability",
        "Повертає відсутній кінець (імовірність 0 або 1), інакше додає точку посередині найширшого кроку ймовірності",
    ),
    ("unlimited", "без обмежень"),
    (
        "As many firings at once as the tokens allow",
        "Стільки одночасних спрацювань, скільки дозволяють маркери",
    ),
    ("constant", "сталий"),
    ("uniform", "рівномірний"),
    ("exponential", "експоненційний"),
    ("normal", "нормальний"),
    ("Erlang", "Ерланга"),
    ("empirical", "емпіричний"),
    ("Templates", "Шаблони"),
    (
        "A template is a pattern of a Petri object: its instances follow it, each with its own name, priority and parameter values. Click one to open it in its tab; drag it onto the net, or ＋, for an instance.",
        "Шаблон є зразком Петрі-об’єкта: екземпляри повторюють його, але кожен має власну назву, пріоритет і значення параметрів. Клацніть шаблон, щоб відкрити його вкладку; перетягніть на мережу або натисніть ＋, щоб додати екземпляр.",
    ),
    ("＋ New", "＋ Новий"),
    (
        "An empty template, opened for editing",
        "Порожній шаблон, відкритий для редагування",
    ),
    (
        "A template made of the selected Petri object, which becomes its first instance. Places of other objects it uses become inputs",
        "Шаблон із виділеного Петрі-об’єкта, який стане його першим екземпляром. Позиції інших об’єктів, які він використовує, стануть входами",
    ),
    (
        "A template made of what is selected: it becomes a Petri object, the template's first instance. Places of other objects it uses become inputs",
        "Шаблон із виділеного: воно стане Петрі-об’єктом, першим екземпляром шаблону. Позиції інших об’єктів, які він використовує, стануть входами",
    ),
    (
        "A template made of the nodes that are in no Petri object: they become one, the template's first instance",
        "Шаблон із вершин, що не належать жодному Петрі-об’єкту: вони стануть об’єктом, першим екземпляром шаблону",
    ),
    ("From object", "З об’єкта"),
    (
        "A template made of a Petri object, or of the selected nodes: select some that are not in a template instance, on the Net tab",
        "Шаблон із Петрі-об’єкта або з виділених вершин: виділіть на вкладці «Мережа» ті, що не належать екземпляру шаблону",
    ),
    (
        "Update it in the library, for other nets",
        "Оновити його в бібліотеці для інших мереж",
    ),
    (
        "Keep it in the library, for other nets",
        "Зберегти його в бібліотеці для інших мереж",
    ),
    (
        "Place an instance in the middle of the net",
        "Поставити екземпляр у середину мережі",
    ),
    (
        "Delete the template; its instances stay, as plain objects",
        "Видалити шаблон; його екземпляри залишаться звичайними об’єктами",
    ),
    ("Delete template", "Видалити шаблон"),
    (
        "{count} instances. Click to open it in its tab and edit it; drag onto the net for an instance there",
        "Екземплярів: {count}. Клацніть, щоб відкрити вкладку й редагувати; перетягніть на мережу, щоб додати там екземпляр",
    ),
    ("None yet", "Поки немає"),
    ("Library", "Бібліотека"),
    (
        "Templates kept on this computer for any net. The bookmark beside a template of the net keeps it here. Drag one onto the net, or ＋, for an instance",
        "Шаблони, збережені на цьому комп’ютері для будь-якої мережі. Закладка біля шаблону мережі зберігає його тут. Перетягніть шаблон на мережу або натисніть ＋, щоб додати екземпляр",
    ),
    ("Empty", "Порожньо"),
    (
        "Remove it from the library (nets using it keep their copy)",
        "Прибрати з бібліотеки (мережі, що його використовують, збережуть копію)",
    ),
    (
        "Drag onto the net for an instance there",
        "Перетягніть на мережу, щоб додати там екземпляр",
    ),
    (
        "{name} removed from the library.",
        "{name} прибрано з бібліотеки.",
    ),
    (
        "The Petri objects, each under the object it lies in. Click one to select it on the net",
        "Петрі-об’єкти, кожен під об’єктом, у якому лежить. Клацніть, щоб виділити його на мережі",
    ),
    (
        "{name} is not finished, so it is not kept: {problem}.",
        "{name} не завершено, тому не збережено: {problem}.",
    ),
    (
        "{name} updated in the library.",
        "{name} оновлено в бібліотеці.",
    ),
    (
        "{name} kept in the library: it is there for every net now.",
        "{name} збережено в бібліотеці: тепер він доступний для кожної мережі.",
    ),
    (
        "A new template: draw its places and transitions here.",
        "Новий шаблон: намалюйте тут його позиції та переходи.",
    ),
    (
        "{name} is not a finished Petri object: {problem}.",
        "{name} не є завершеним Петрі-об’єктом: {problem}.",
    ),
    (
        "Template {name} made; {a} is its first instance.",
        "Шаблон {name} створено; {a} є його першим екземпляром.",
    ),
    (
        " {dropped_arcs} arcs from its places to other objects' transitions are not part of it: a template holds only its own arcs.",
        " Дуги від його позицій до переходів інших об’єктів (усього {dropped_arcs}) до нього не входять: шаблон містить лише власні дуги.",
    ),
    ("Template: {name}", "Шаблон: {name}"),
    ("Close tab", "Закрити вкладку"),
    ("Template", "Шаблон"),
    (
        "Not finished, so it cannot be placed or kept yet: {problem}.",
        "Не завершено, тому поки не можна ані поставити, ані зберегти: {problem}.",
    ),
    ("No instances yet.", "Екземплярів поки немає."),
    ("Instances: {a}", "Екземпляри: {a}"),
    (
        "Edits here are made in every instance. Inputs (dashed) are connected by each instance to a place of another object.",
        "Зміни тут повторюються в кожному екземплярі. Входи (пунктирні) кожен екземпляр під’єднує до позиції іншого об’єкта.",
    ),
    (
        "Values each instance may set differently; mark them in the panels of nodes and arcs",
        "Значення, які кожен екземпляр може задати по-своєму; позначайте їх у панелях вершин і дуг",
    ),
    ("Not a parameter", "Не параметр"),
    ("Place instance", "Поставити екземпляр"),
    (
        "A new instance in the middle of the net",
        "Новий екземпляр у середині мережі",
    ),
    (
        "Its instances stay, as plain objects",
        "Його екземпляри залишаться звичайними об’єктами",
    ),
    (
        "Deleted template {name} (Ctrl+Z brings it back).",
        "Шаблон {name} видалено (Ctrl+Z поверне його).",
    ),
    (
        "Deleted template {name}; its {kept} instances stay, as plain objects (Ctrl+Z brings it back).",
        "Шаблон {name} видалено; його екземпляри (усього {kept}) залишилися звичайними об’єктами (Ctrl+Z поверне його).",
    ),
    (
        "{name} is not finished, so it has no instances yet: {problem}. Open it and finish it first.",
        "{name} не завершено, тому екземплярів ще не може бути: {problem}. Спершу відкрийте й завершіть його.",
    ),
    (
        "{name} placed. Drag its name to move it. Connect its inputs (dashed) in its panel, or by a line from a dashed place to a place.",
        "{name} поставлено. Тягніть за назву, щоб перемістити. Під’єднайте його входи (пунктирні) в його панелі або лінією від пунктирної позиції до позиції.",
    ),
    (
        "{inner} cannot go into {outer}: a template would lie inside itself.",
        "{inner} не можна помістити в {outer}: шаблон лежав би всередині самого себе.",
    ),
    (
        "{name} placed in {outer}: its instances now hold one too.",
        "{name} поставлено в {outer}: тепер він є й у кожному його екземплярі.",
    ),
    ("every {t} in it", "кожен {t} у ньому"),
    ("Per instance", "Для кожного екземпляра"),
    (
        "A parameter: each instance may set its own value (in the instance's panel); the value here is the default",
        "Параметр: кожен екземпляр може задати власне значення (у своїй панелі); значення тут є типовим",
    ),
    (
        "A value of {name} that sets this in {reach}",
        "Значення {name}, яке задає це в {reach}",
    ),
    ("Input", "Вхід"),
    (
        "Each instance connects this place to a place of another object (it is drawn dashed there), or keeps it as a place of its own",
        "Кожен екземпляр під’єднує цю позицію до позиції іншого об’єкта (там вона пунктирна) або залишає її власною",
    ),
    (
        "In {object_name}, an instance of {name}: it comes from the template.",
        "В об’єкті {object_name}, екземплярі шаблону {name}: береться із шаблону.",
    ),
    ("Parameters of {object_name}", "Параметри {object_name}"),
    (
        "The same in every instance.",
        "Однаково в кожному екземплярі.",
    ),
    (
        "Initial tokens: {initial_tokens}",
        "Початкові маркери: {initial_tokens}",
    ),
    ("Priority: {priority}", "Пріоритет: {priority}"),
    ("Channels: {a}", "Канали: {a}"),
    ("no limit", "без обмежень"),
    ("Kind: {kind}", "Вид: {kind}"),
    ("Weight: {weight}", "Кратність: {weight}"),
    (
        "Not connected (own place)",
        "Не під’єднано (власна позиція)",
    ),
    ("Connected to", "Під’єднано до"),
    (
        "An input of the template: the place of another object it stands for. You can also draw a line from it to a place",
        "Вхід шаблону: позиція іншого об’єкта, яку він представляє. Можна також провести лінію від нього до позиції",
    ),
    (
        "Back to the template's value",
        "Повернути значення із шаблону",
    ),
    ("Edit template", "Редагувати шаблон"),
    (
        "Open the template: its edits are made in every instance",
        "Відкрити шаблон: його зміни повторюються в кожному екземплярі",
    ),
    ("Unlink", "Від’єднати"),
    (
        "Make this object a plain one, edited on its own",
        "Зробити цей об’єкт звичайним, щоб редагувати його окремо",
    ),
    (
        "Part of {root_name}, an instance of {template}: it comes from that template. Open {template} to change it.",
        "Частина {root_name}, екземпляра шаблону {template}: береться з того шаблону. Відкрийте {template}, щоб змінити.",
    ),
    ("Make template", "Створити шаблон"),
    (
        "A template made of this object, which becomes its first instance; more instances come from the Templates panel",
        "Шаблон із цього об’єкта, який стане його першим екземпляром; інші екземпляри додають із панелі «Шаблони»",
    ),
    ("Instance of {name}", "Екземпляр шаблону {name}"),
    (
        "{inputs} inputs: select a dashed place to connect it, or draw a line from it to a place.",
        "Входів: {inputs}. Виділіть пунктирну позицію, щоб під’єднати її, або проведіть лінію від неї до позиції.",
    ),
    ("Rotation", "Поворот"),
    (
        "Turns the template's layout in this instance, clockwise",
        "Повертає розташування шаблону в цьому екземплярі, за годинниковою стрілкою",
    ),
    // Export.
    ("Export picture", "Експорт зображення"),
    ("Style", "Стиль"),
    ("Figure", "Рисунок"),
    (
        "As figures in a report: black on white, places shared with other objects shaded, parameters in italics, DejaVu Sans",
        "Як рисунки у звіті: чорним по білому, позиції, спільні з іншими об’єктами, заштриховано, параметри курсивом, DejaVu Sans",
    ),
    ("As on the canvas", "Як на полотні"),
    (
        "As the editor draws it, in the light theme",
        "Як малює редактор, у світлій темі",
    ),
    ("What", "Що"),
    ("The Petri net", "Мережа Петрі"),
    (
        "The one net the model stands for: every reference place fused into its place, without objects",
        "Єдина мережа, яку задає модель: кожна позиція-посилання злита зі своєю позицією, без об’єктів",
    ),
    ("The Petri-object model", "Петрі-об’єктна модель"),
    (
        "The objects in their frames, with dashed lines from each reference place to its place",
        "Об’єкти в рамках, пунктирні лінії від кожної позиції-посилання до її позиції",
    ),
    (
        "The Petri-object model, folded",
        "Петрі-об’єктна модель, згорнута",
    ),
    (
        "The objects as boxes, laid out as in the Folded view",
        "Об’єкти як блоки, розташовані як у вигляді «Згорнуто»",
    ),
    (
        "Each Petri object, a picture each ({objects})",
        "Кожен Петрі-об’єкт окремим зображенням ({objects})",
    ),
    ("Each template ({templates})", "Кожен шаблон ({templates})"),
    ("Scheme of the objects", "Схема об’єктів"),
    (
        "A card per object with the places it shares (its ports), and lines between the ports of one place",
        "Картка для кожного об’єкта зі спільними позиціями (його точками) і лінії між точками однієї позиції",
    ),
    ("Format", "Формат"),
    (
        "Vector: sharp at any size, editable in Inkscape and others",
        "Векторний: чіткий за будь-якого розміру, редагується в Inkscape та інших програмах",
    ),
    ("Scale", "Масштаб"),
    ("Background", "Тло"),
    ("White", "Біле"),
    ("Transparent", "Прозоре"),
    ("Language of captions", "Мова підписів"),
    (
        "Of the words added to the pictures, such as “an instance of”; the names in the net stay as they are",
        "Мова слів, які програма додає на зображення, як-от «екземпляр шаблону»; назви в мережі не змінюються",
    ),
    ("Choose what to export.", "Виберіть, що експортувати."),
    (
        "One file: you choose its name.",
        "Один файл: ви виберете його назву.",
    ),
    (
        "{n} files: you choose the folder.",
        "Файлів: {n}. Ви виберете теку.",
    ),
    ("Export…", "Експортувати…"),
    ("the export stopped", "експорт перервано"),
    ("Could not export: {e}", "Не вдалося експортувати: {e}"),
    ("Exporting", "Експорт"),
    ("{done} of {total}", "{done} з {total}"),
    ("Writing {current}", "Записується {current}"),
    ("an instance of {t}", "екземпляр шаблону {t}"),
    ("1 instance: {a}", "1 екземпляр: {a}"),
    ("{n} instances: {a}", "Екземплярів {n}: {a}"),
    (
        "Nothing to export: the net is empty.",
        "Нічого експортувати: мережа порожня.",
    ),
    ("Exported {a}.", "Експортовано {a}."),
    ("Folder for the pictures", "Тека для зображень"),
    (
        "Exported {n} pictures to {a}.",
        "Експортовано зображень: {n}, у {a}.",
    ),
    ("Keyboard and mouse", "Клавіатура й миша"),
    ("How to work", "Як працювати"),
    ("About Petri Illustrator", "Про Petri Illustrator"),
    ("Modes", "Режими"),
    ("Tools (Edit mode)", "Інструменти (режим редагування)"),
    (
        "Place: click on empty space to add one",
        "Позиція: клацніть на порожньому місці, щоб додати",
    ),
    (
        "Arc: drag from a place to a transition or back",
        "Дуга: протягніть від позиції до переходу або назад",
    ),
    ("Hold A", "Утримувати A"),
    (
        "Wheel of arc kinds: release over one to take it",
        "Колесо видів дуг: відпустіть над видом, щоб вибрати його",
    ),
    (
        "Drop the arc being drawn and the selection",
        "Скасувати дугу, яку малюєте, і виділення",
    ),
    ("Click, Shift+click", "Клацання, Shift+клацання"),
    (
        "Select one; add or remove one",
        "Виділити одне; додати або прибрати одне",
    ),
    ("Drag on empty space", "Порожнім місцем"),
    (
        "Selection box (Shift adds)",
        "Рамка виділення (Shift додає)",
    ),
    ("Select everything", "Виділити все"),
    ("Delete the selection", "Видалити виділене"),
    (
        "Turn the selected transitions; reverse the arcs, if only arcs are selected",
        "Повернути виділені переходи; якщо виділено лише дуги — розвернути їх",
    ),
    ("+, −", "+, −"),
    (
        "One token more or less in the selected places; one more or less in the weight, if only arcs are selected",
        "На один маркер більше чи менше у виділених позиціях; якщо виділено лише дуги — на одиницю більша чи менша вага",
    ),
    (
        "It belongs to a template: open the template to change it",
        "Це частина шаблону: щоб змінити, відкрийте шаблон",
    ),
    (
        "It takes the value of the parameter {symbol}: change it there",
        "Значення береться з параметра {symbol}: змініть його там",
    ),
    ("Alt while dragging", "Alt і тягнути"),
    ("Move off the grid", "Рухати не по сітці"),
    ("Editing", "Правки"),
    (
        "Copy, cut, paste under the pointer",
        "Копіювати, вирізати, вставити під вказівником",
    ),
    (
        "Make a Petri object of the selection",
        "Створити Петрі-об’єкт із виділеного",
    ),
    ("Arrange the net", "Упорядкувати мережу"),
    ("Scroll", "Прокрутка"),
    ("Pan", "Рухати полотно"),
    ("Ctrl+scroll", "Ctrl+прокрутка"),
    ("Zoom", "Масштаб"),
    ("Right or middle drag", "Права або середня кнопка"),
    ("Fit the net to the window", "Умістити мережу у вікно"),
    (
        "The origin of the grid to the middle",
        "Початок сітки в середину",
    ),
    ("New net", "Нова мережа"),
    ("Open", "Відкрити"),
    ("Save as", "Зберегти як"),
    (
        "The switch at the top (or Shift+E, Shift+T, Shift+S): Edit builds the net, Token game fires transitions by hand (enabled ones are green; click one, or Step), Simulation runs the net in time and gathers statistics.",
        "Перемикач угорі (або Shift+E, Shift+T, Shift+S): «Редагування» будує мережу, у «Грі маркерів» переходи запускають вручну (дозволені зелені; клацніть перехід або натисніть «Крок»), «Імітація» виконує мережу в часі та збирає статистику.",
    ),
    ("Places, transitions, arcs", "Позиції, переходи, дуги"),
    (
        "Pick a tool on the rail left of the canvas (or press its key) and click on empty space. An arc goes from a place to a transition or back. The selected item's properties are in the panel on the right: name, tokens, delay, priority, probability, channels, weight.",
        "Виберіть інструмент на панелі ліворуч від полотна (або натисніть його клавішу) і клацніть на порожньому місці. Дуга йде від позиції до переходу або назад. Властивості виділеного видно в панелі праворуч: назва, маркери, затримка, пріоритет, імовірність, канали, кратність.",
    ),
    ("Arc kinds", "Види дуг"),
    (
        "Standard arcs take tokens; information arcs only read a place. The special kinds: inhibitor (fires only below the weight), hold (interrupts a firing when the place drops), dynamic priority (adds weight × tokens to the priority). Choose the kind in the Arc tool's corner or by holding A. Output arcs are always standard.",
        "Звичайні дуги забирають маркери; інформаційні лише читають позицію. Особливі види: інгібіторна (дозволяє спрацювання, лише поки маркерів менше за кратність), утримувальна (перериває спрацювання, коли маркерів у позиції стає замало), динамічний пріоритет (додає кратність × маркери до пріоритету). Вид вибирають у кутку інструмента «Дуга» або утримуючи A. Вихідні дуги завжди звичайні.",
    ),
    ("Petri objects", "Петрі-об’єкти"),
    (
        "Select a finished net (every transition takes and puts tokens, every place has an arc) and press Ctrl+G. Objects share only places: Use in adds a reference place, drawn dashed, that stands for a place of another object, and so does a line (Arc tool) drawn from a place of one object to a place of another; give it a Name of its own to call it otherwise in its object. Many equal objects, say 200 cameras, are one object with that Count in its panel: it is drawn ×200, and a run has 200 copies of it, each with its own tokens and delays, sharing the places outside it. Copies may differ in parameters of a template and in the places they are connected to: Differences between copies in the panel is a table with a row for each. A place of the object marked Shared is one for all the copies, not one in each. A net drawn whole becomes objects by its repeats: select one part, Find repeats, and choose which of the same parts to make; they become instances of one template.",
        "Виділіть завершену мережу (кожен перехід забирає й кладе маркери, кожна позиція має дугу) і натисніть Ctrl+G. Об’єкти мають спільні лише позиції: «Використати в» додає пунктирну позицію-посилання, яка представляє позицію іншого об’єкта; те саме робить лінія (інструмент «Дуга») від позиції одного об’єкта до позиції іншого. Дайте їй власну назву, щоб у своєму об’єкті вона називалася інакше. Багато однакових об’єктів, скажімо 200 камер, — це один об’єкт із такою «Кількістю» в панелі: на схемі він має позначку ×200, а в імітації працюють 200 його копій, кожна зі своїми маркерами й затримками, і всі вони мають спільні позиції поза об’єктом. Копії можуть відрізнятися параметрами шаблону й позиціями, з якими вони з’єднані: «Відмінності копій» у панелі — це таблиця з рядком на кожну. Позиція об’єкта з позначкою «Спільна» одна на всі копії, а не своя в кожної. Уже намальована мережа стає об’єктами за повторами: виділіть одну частину, натисніть «Знайти повтори» й виберіть, з яких однакових частин зробити об’єкти; вони стануть екземплярами одного шаблону.",
    ),
    (
        "The Templates panel makes a template of an object; its instances follow it, and parameters marked Per instance take values of each instance. The Library keeps templates for every net.",
        "Панель «Шаблони» створює шаблон з об’єкта; екземпляри повторюють його, а параметри з позначкою «Для кожного екземпляра» мають у кожного свої значення. «Бібліотека» зберігає шаблони для всіх мереж.",
    ),
    (
        "Set the end time, warm-up and seed, then Run. Statistics show per place and transition; the Speed slider shows the run in model time, or Max for at once. Wind goes at full speed until a condition comes true, say Done ≥ 3; conditions are joined by all or any, in groups if need be, and are saved with the net.",
        "Задайте кінцевий час, розгін і зерно, потім натисніть «Запуск». Статистику видно для кожної позиції та переходу; повзунок «Швидкість» показує запуск у модельному часі, а «Макс.» виконує його одразу. «Промотати» йде на повній швидкості, доки не справдиться умова, скажімо, Готово ≥ 3; умови поєднуються як «усі» чи «будь-яка», за потреби групами, і зберігаються разом із мережею.",
    ),
    ("AI assistants", "ШІ-асистенти"),
    (
        "The MCP menu shows whether the window serves MCP and how to connect Claude or another client, which can then read, edit and simulate the net you see.",
        "Меню MCP показує, чи обслуговує вікно MCP і як під’єднати Claude або інший клієнт, який зможе читати, редагувати й імітувати мережу, яку ви бачите.",
    ),
    ("Documentation on GitHub", "Документація на GitHub"),
    ("Report a problem", "Повідомити про проблему"),
    ("More in the README on GitHub", "Більше в README на GitHub"),
    ("Version {a}", "Версія {a}"),
    (
        "An editor and simulator of Petri nets and Petri-object models.",
        "Редактор та імітатор мереж Петрі й Петрі-об’єктних моделей.",
    ),
    ("License: {a}", "Ліцензія: {a}"),
    // MCP.
    ("off", "вимкнено"),
    ("Serving at {address}", "Працює за адресою {address}"),
    (
        "While this program is open, a connected assistant can work on the net shown here; nothing else needs to be open.",
        "Поки програму відкрито, під’єднаний асистент може працювати з мережею, яку тут видно; більше нічого відкривати не треба.",
    ),
    ("Off: {e}", "Вимкнено: {e}"),
    ("Connect an AI assistant…", "Під’єднати ШІ-асистента…"),
    (
        "Let Claude or another MCP client read and edit the net",
        "Дозволити Claude або іншому клієнту MCP читати й редагувати мережу",
    ),
    (
        "Copy the Claude Code command",
        "Копіювати команду для Claude Code",
    ),
    (
        "Copied the command that adds this program to Claude Code.",
        "Скопійовано команду, що додає цю програму до Claude Code.",
    ),
    (
        "Copy the Claude Desktop config",
        "Копіювати налаштування для Claude Desktop",
    ),
    (
        "For claude_desktop_config.json (Settings → Developer → Edit Config)",
        "Для claude_desktop_config.json (Settings → Developer → Edit Config)",
    ),
    (
        "Copied the entry for claude_desktop_config.json.",
        "Скопійовано запис для claude_desktop_config.json.",
    ),
    ("Connect an AI assistant", "Під’єднання ШІ-асистента"),
    (
        "MCP is on at {address} for as long as this program is open; this window only tells how to set up a client, and need not stay open.",
        "MCP працює за адресою {address}, поки програму відкрито; це вікно лише пояснює, як налаштувати клієнт, і його можна закрити.",
    ),
    ("MCP is off: {e}", "MCP вимкнено: {e}"),
    (
        "Set up the client once, as below. From then on it connects by itself when you work with it, and if this program is closed it opens it. The assistant works on the net open here: it can read and edit it, make templates, simulate, save and export pictures; every change shows at once and can be undone.",
        "Налаштуйте клієнт один раз, як показано нижче. Далі він під’єднується сам, коли ви з ним працюєте, а якщо програму закрито, відкриває її. Асистент працює з мережею, відкритою тут: може читати й редагувати її, створювати шаблони, запускати імітацію, зберігати й експортувати зображення; кожну зміну видно одразу, і її можна скасувати.",
    ),
    (
        "Add to claude_desktop_config.json (Settings → Developer → Edit Config):",
        "Додайте до claude_desktop_config.json (Settings → Developer → Edit Config):",
    ),
    (
        "How it works: the client starts this program with --mcp-stdio, a bridge with no window that passes messages on to the open window. The path above is this copy of the program: if you move it or use another build, copy the setup again. Another port: set PETRI_ILLUSTRATOR_MCP_PORT.",
        "Як це працює: клієнт запускає цю програму з --mcp-stdio, тобто як міст без вікна, що передає повідомлення відкритому вікну. Шлях вище веде до цієї копії програми: якщо перемістите її або візьмете іншу збірку, скопіюйте налаштування знову. Інший порт: задайте PETRI_ILLUSTRATOR_MCP_PORT.",
    ),
    (
        "{a} places, {b} transitions, {c} arcs",
        "Позицій: {a}, переходів: {b}, дуг: {c}",
    ),
    ("AI assistant: {tool}.", "ШІ-асистент: {tool}."),
    (
        "AI assistant: {tool} failed: {e}",
        "ШІ-асистент: {tool} не вдалося: {e}",
    ),
    (
        "Coloured tokens are on: click to do without them",
        "Кольорові маркери ввімкнено: натисніть, щоб обійтися без них",
    ),
    (
        "Coloured tokens: kinds of tokens the net tells apart. Click to turn them on",
        "Кольорові маркери: види маркерів, які мережа розрізняє. Натисніть, щоб увімкнути",
    ),
    ("Turn coloured tokens off?", "Вимкнути кольорові маркери?"),
    (
        "All tokens of the net become plain black ones, as many as there are now, and the arcs take and put as many plain ones. The list of the colours and the delays and priorities set by colour are removed.",
        "Усі маркери мережі стануть звичайними чорними, у тій самій кількості, а дуги братимуть і кластимуть стільки ж звичайних. Список кольорів, а також затримки й пріоритети за кольорами буде вилучено.",
    ),
    (
        "Turning them on again does not bring the colours back.",
        "Повторне ввімкнення не поверне кольори.",
    ),
    ("Turn off", "Вимкнути"),
    (
        "Undo (Ctrl+Z) takes this step back",
        "Скасування (Ctrl+Z) повертає цей крок",
    ),
    ("Token colours", "Кольори маркерів"),
    ("Token colours ({a})", "Кольори маркерів ({a})"),
    (
        "Kinds of tokens the net tells apart. An arc takes tokens of a colour, or of any one, which then leave in the colour they came in. The dots show it; the colours of lines are decoration only.",
        "Види маркерів, які мережа розрізняє. Дуга забирає маркери певного кольору або будь-якого, і тоді вони виходять того ж кольору, якого зайшли. Колір видно на точках; кольори ліній — лише оздоблення.",
    ),
    ("＋ colour", "＋ колір"),
    (
        "Give every colour a name of its own",
        "Дайте кожному кольору власну назву",
    ),
    (
        "Renaming keeps the tokens and arcs of it",
        "Перейменування зберігає його маркери й дуги",
    ),
    (
        "Places, transitions and arcs it is used in",
        "Позиції, переходи й дуги, де його вжито",
    ),
    (
        "Remove the colour and its tokens",
        "Вилучити колір і його маркери",
    ),
    ("plain", "звичайні"),
    (
        "Tokens of this colour at the start, besides the plain ones",
        "Маркери цього кольору на початку, крім звичайних",
    ),
    ("Plain tokens", "Звичайні маркери"),
    ("Any colour", "Будь-який колір"),
    ("Several colours", "Кілька кольорів"),
    ("Which tokens", "Які маркери"),
    (
        "Of any colour: the transition takes tokens of one colour, the same by all such arcs, and puts tokens of that colour out by its arcs of any colour. An arc that only tests a place counts all colours together.",
        "Будь-якого кольору: перехід забирає маркери одного кольору, того самого всіма такими дугами, і віддає маркери цього кольору своїми дугами будь-якого кольору. Дуга, що лише перевіряє позицію, рахує всі кольори разом.",
    ),
    ("By colour", "За кольором"),
    (
        "For a colour without values of its own, and for plain tokens, those above hold.",
        "Для кольору без власних значень і для звичайних маркерів діють значення, вказані вище.",
    ),
    (
        "Fired {name} with tokens: {colour}.",
        "Спрацював {name}, маркери: {colour}.",
    ),
];

/// Kinds of arcs, by their ids.
pub(super) const KINDS: &[(&str, &str)] = &[
    ("standard", "звичайна"),
    ("information", "інформаційна"),
    ("inhibitor", "інгібіторна"),
    ("hold", "утримувальна"),
    ("dynamic-priority", "динамічний пріоритет"),
];

/// Errors and warnings made by the other crates, or shared with AI assistants, in English: found
/// by their fixed parts.
pub(super) const PROBLEMS: &[(&str, &str)] = &[
    ("unknown place {}", "невідома позиція {}"),
    ("unknown transition {}", "невідомий перехід {}"),
    ("unknown arc kind `{}`", "невідомий вид дуги `{}`"),
    (
        "output arcs must be standard, found `{}`",
        "вихідні дуги мають бути звичайними, а тут `{}`",
    ),
    ("transition {} is not enabled", "перехід {} не дозволений"),
    (
        "transition {} has an invalid delay",
        "у переходу {} некоректна затримка",
    ),
    (
        "transition {} has no channels",
        "у переходу {} немає каналів",
    ),
    ("unknown Petri object {}", "невідомий Петрі-об’єкт {}"),
    (
        "Petri object {} lies inside itself",
        "Петрі-об’єкт {} лежить усередині самого себе",
    ),
    (
        "reference place {} does not stand for a place",
        "позиція-посилання {} не представляє жодної позиції",
    ),
    (
        "transition {} has a probability outside 0..1",
        "у переходу {} ймовірність поза межами 0..1",
    ),
    ("no parameter named `{}`", "немає параметра `{}`"),
    (
        "the value of parameter `{}` does not fit a {}",
        "значення параметра `{}` не підходить для поля «{}»",
    ),
    (
        "parameter `{}` has an empty or repeated name, or no finite value",
        "у параметра `{}` порожня чи повторена назва або немає скінченного значення",
    ),
    (
        "a `{}` arc cannot have weight {}",
        "дуга `{}` не може мати кратність {}",
    ),
    (
        "{} keep firing with zero delay at time {}, so time cannot move on; give one of them a delay",
        "{} спрацьовують без затримки в момент {}, тому час не може йти далі; задайте затримку одному з них",
    ),
    (
        "`{}` starts more than {} firings at time {}, too many to run; give it a number of channels, or fewer tokens to take",
        "`{}` починає понад {} спрацьовувань у момент {}, це забагато для прогону; задайте кількість каналів або зменште кількість маркерів, які він забирає",
    ),
    (
        "with all the copies of its objects the net would have more than {} places and transitions",
        "з усіма копіями об’єктів мережа мала б понад {} позицій і переходів",
    ),
    (
        "the count of Petri object {} is zero",
        "кількість Петрі-об’єкта {} дорівнює нулю",
    ),
    ("invalid file: {}", "некоректний файл: {}"),
    ("not a {} file (format `{}`)", "це не файл {} (формат `{}`)"),
    (
        "format version {} is newer than supported version {}",
        "версія формату {} новіша за підтримувану версію {}",
    ),
    ("invalid XML: {}", "некоректний XML: {}"),
    ("invalid PNML: {}", "некоректний PNML: {}"),
    (
        "the root element is not <pnml>",
        "кореневий елемент не <pnml>",
    ),
    ("no <net>", "немає <net>"),
    (
        "an arc without source or target",
        "дуга без початку або кінця",
    ),
    (
        "arc {} does not join a place and a transition",
        "дуга {} не з’єднує позицію та перехід",
    ),
    (
        "The net type is {}; it is read as a place/transition net.",
        "Тип мережі {}; її прочитано як мережу позицій і переходів.",
    ),
    ("The templates are skipped: {}", "Шаблони пропущено: {}"),
    (
        "The parameter values are skipped: {}",
        "Значення параметрів пропущено: {}",
    ),
    (
        "The parameter values of a page are skipped: {}",
        "Значення параметрів сторінки пропущено: {}",
    ),
    (
        "Reference place {} refers to no place; its arcs are skipped.",
        "Позиція-посилання {} не вказує на жодну позицію; її дуги пропущено.",
    ),
    (
        "Parameter {} has no value in the file; it starts at {}.",
        "Параметр {} не має значення у файлі; початкове значення {}.",
    ),
    (
        "{}: the {} distribution is not supported yet; a constant delay of {} is used.",
        "{}: розподіл {} ще не підтримується; узято сталу затримку {}.",
    ),
    (
        "Arc {}: an output arc can only be standard; it was read as one.",
        "Дуга {}: вихідна дуга може бути лише звичайною; її так і прочитано.",
    ),
    (
        "Arc {} has an end that is not in the file; it is skipped.",
        "Дуга {} має кінець, якого немає у файлі; її пропущено.",
    ),
    (
        "{} takes no tokens (an input arc that consumes them, not an information or a special one)",
        "{} не забирає маркерів (потрібна вхідна дуга, що їх забирає, а не інформаційна чи особлива)",
    ),
    (
        "{} take no tokens (an input arc that consumes them, not an information or a special one)",
        "{} не забирають маркерів (потрібна вхідна дуга, що їх забирає, а не інформаційна чи особлива)",
    ),
    (
        "{} puts no tokens out (an output arc)",
        "{} не кладе маркерів (потрібна вихідна дуга)",
    ),
    (
        "{} put no tokens out (an output arc)",
        "{} не кладуть маркерів (потрібна вихідна дуга)",
    ),
    ("{} is connected to nothing", "{} ні з чим не з’єднано"),
    ("{} are connected to nothing", "{} ні з чим не з’єднано"),
    ("the picture is too large", "зображення завелике"),
    (
        "port {} is taken ({}); another Petri Illustrator window may be serving",
        "порт {} зайнято ({}); можливо, його обслуговує інше вікно Petri Illustrator",
    ),
    (
        "no colour of tokens named `{}`",
        "немає кольору маркерів `{}`",
    ),
    (
        "the colour of tokens `{}` has an empty or repeated name",
        "назва кольору маркерів `{}` порожня або повторюється",
    ),
    (
        "transition {} puts tokens of any colour but takes none of any colour",
        "перехід {} віддає маркери будь-якого кольору, але не забирає маркерів будь-якого кольору",
    ),
];
