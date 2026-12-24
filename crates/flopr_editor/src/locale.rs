use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    Russian,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Russian];

    pub fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Russian => "Русский",
        }
    }
}

thread_local! {
    static LANGUAGE: Cell<Language> = const { Cell::new(Language::English) };
}

pub fn set_language(language: Language) {
    LANGUAGE.set(language);
}

pub fn tr(text: &str) -> &str {
    if LANGUAGE.get() == Language::English {
        return text;
    }
    match text {
        "Language" => "Язык",
        "Projects" => "Проекты",
        "2D / 3D Engine" => "Движок 2D и 3D",
        "Project" => "Проект",
        "Project Hub" => "Менеджер проектов",
        "Editor Settings" => "Настройки редактора",
        "Editor Settings..." => "Настройки редактора…",
        "Project Settings" => "Настройки проекта",
        "Project Plugins..." => "Плагины проекта…",
        "Project Plugins" => "Плагины проекта",
        "Refresh" => "Обновить",
        "Load order" => "Порядок загрузки",
        "Filter plugins or exports..." => "Поиск плагинов, префабов и модулей…",
        "Place a manifest in your project to add a plugin:" => "Чтобы добавить плагин, создайте манифест в проекте:",
        "New plugins are disabled by default." => "Новые плагины по умолчанию выключены.",
        "No matching plugins" => "Плагины не найдены",
        "Blocked" => "Заблокирован",
        "Disabled" => "Выключен",
        "Dependencies" => "Зависимости",
        "Copy import" => "Копировать импорт",
        "Add to scene" => "Добавить на сцену",
        "Stop playback and timeline preview to edit plugins." => "Остановите игру и предпросмотр таймлайна для редактирования плагинов.",
        "Stop playback and timeline preview to insert a prefab." => "Остановите игру и предпросмотр таймлайна для вставки префаба.",
        "Project Settings..." => "Настройки проекта…",
        "Appearance & Theme" => "Внешний вид",
        "Workspace" => "Рабочее пространство",
        "Experience Mode" => "Режим интерфейса",
        "Vibe Coder" => "Вайбкодер",
        "Standard" => "Обычный",
        "Expert" => "Эксперт",
        "Focused viewport, essential controls & AI-first workflow" => {
            "Чистый вьюпорт, главные параметры и фокус на ИИ"
        }
        "Balanced indie workspace with collapsible advanced settings" => {
            "Сбалансированный интерфейс со сворачиваемыми настройками"
        }
        "Full IDE with all technical panels and low-level parameters" => {
            "Полная IDE со всеми техническими панелями и параметрами"
        }
        "Design Style" => "Стиль оформления",
        "Accent Color" => "Цвет акцента",
        "Accent:" => "Акцент",
        "Custom:" => "Свой цвет",
        "Custom" => "Свой цвет",
        "Material 3 Expressive" => "Material 3 Expressive",
        "Liquid Glass" => "Жидкое стекло",
        "Pro Studio" => "Pro Studio",
        "Tonal surfaces, containment groups & spring morphing" => {
            "Тональные слои, группы-контейнеры и пружинный морфинг"
        }
        "Solid content layers with refractive floating navigation" => {
            "Чёткие панели контента и преломляющие плавающие капсулы"
        }
        "Neutral precision dark ladder with crisp hairline borders" => {
            "Нейтральная тёмная иерархия и тонкие контрастные границы"
        }
        "Command Palette" => "Палитра команд",
        "Type a command, entity, mode, or asset..." => {
            "Поиск команды, объекта, режима или темы…"
        }
        "No matching commands" => "Команды не найдены",
        "Export" => "Экспорт",
        "Advanced" => "Расширенные",
        "Snap" => "Привязка",
        "UI Scale:" | "UI Scale: " => "Масштаб интерфейса ",
        "Editor Behavior" => "Поведение редактора",
        "Show startup & loading animations" => "Анимации запуска и загрузки",
        "Show AI agent project notifications" => "Уведомления о действиях ИИ-агента",
        "Auto-save scene before Play" => "Сохранять сцену перед запуском",
        "Show scene grid by default" => "Показывать сетку сцены по умолчанию",
        "Show 2D colliders by default" => "Показывать коллайдеры 2D по умолчанию",
        "Snap to grid by default" => "Привязывать к сетке по умолчанию",
        "Step " => "Шаг ",
        "Default Folder:" => "Папка по умолчанию",
        "Open Config Folder" => "Открыть папку настроек",
        "Clear Recent Projects" => "Очистить список недавних",
        "Customize theme style, accent palette, motion, and editor defaults." => {
            "Тема, цвет акцента, анимации и параметры редактора."
        }
        "Spring animations & playful micro-effects" => "Пружинные анимации и эффекты",
        "Use Custom" => "Выбрать",
        "Flopr Updates" => "Обновления Flopr",
        "Check for updates at startup" => "Проверять обновления при запуске",
        "Check for updates now" => "Проверить обновления",
        "Installed version" => "Установленная версия",
        "Available version" => "Доступная версия",
        "Open GitHub release" => "Открыть релиз на GitHub",
        "Download and run installer" => "Скачать и запустить установщик",
        "Checking GitHub…" => "Проверяем GitHub…",
        "You have the latest version." => "У вас установлена последняя версия.",
        "Download this release from GitHub." => "Скачать эту версию можно на GitHub.",
        "Downloading and verifying the installer…" => "Скачиваем и проверяем установщик…",
        "Installer started. Save any open work before closing Flopr." => {
            "Установщик запущен. Перед закрытием Flopr сохраните работу."
        }
        "Update failed." => "Не удалось выполнить обновление.",
        "Check again" => "Проверить снова",
        "The background task ended unexpectedly." => "Фоновая задача завершилась неожиданно.",
        "New Project" | "Create New Project" => "Новый проект",
        "New MCP Project" => "Новый проект MCP",
        "Project Details" => "Параметры проекта",
        "Project Name" | "Project name" | "Project Name:" => "Имя проекта",
        "Project folder" => "Папка проекта",
        "Location" => "Расположение",
        "Browse" => "Обзор",
        "Browse..." => "Обзор…",
        "Choose Template" => "Выбор шаблона",
        "Blank 2D" => "Пустая сцена 2D",
        "Platformer 2D" => "Платформер 2D",
        "Top-Down 2D" => "Вид сверху 2D",
        "3D Sandbox" => "Песочница 3D",
        "Clean 2D scene with an orthographic camera." => {
            "Пустая сцена 2D с ортографической камерой."
        }
        "Player with jump, TileMap floor, one-way platform, pickup, and HUD." => {
            "Игрок с прыжком, тайловый пол, односторонняя платформа, предмет и интерфейс."
        }
        "Zero-gravity arena, 8-way player movement, shooting prefab, and camera follow." => {
            "Арена без гравитации, движение в восьми направлениях, стрельба и следящая камера."
        }
        "3D perspective camera, ground plane, and rotating lit cube." => {
            "Перспективная камера 3D, пол и вращающийся куб с освещением."
        }
        "Create & Open" => "Создать и открыть",
        "Create project" => "Создать проект",
        "Create" => "Создать",
        "Open" => "Открыть",
        "Opening" => "Открываем",
        "Loading project & scene..." => "Загрузка проекта и сцены…",
        "Compiling scripts..." => "Компиляция скриптов…",
        "Preparing 2D & UI textures..." => "Подготовка 2D и UI текстур…",
        "Preparing 3D meshes & materials..." => "Подготовка 3D-моделей и материалов…",
        "Finalizing editor..." => "Подготовка редактора…",
        "Open Folder" => "Открыть папку",
        "Open Folder..." => "Открыть папку…",
        "Open Path" => "Открыть по пути",
        "Paste project path..." => "Вставьте путь к проекту…",
        "Search projects by name or path..." => "Поиск по названию или пути проекта…",
        "Clear search" => "Очистить поиск",
        "Refresh projects" => "Обновить список проектов",
        "No matching projects" => "Проекты не найдены",
        "No project" | "No Project" | "No project loaded." => "Проект не открыт",
        "Current project" => "Текущий проект",
        "No scenes" => "Нет сцен",
        "Show in Explorer" => "Показать в Проводнике",
        "Project actions" => "Действия с проектом",
        "Rename..." => "Переименовать…",
        "Rename" => "Переименовать",
        "Rename Project" => "Переименовать проект",
        "Remove from Recent" => "Убрать из недавних",
        "Delete Project..." => "Удалить проект…",
        "Delete Project?" => "Удалить проект?",
        "Move to Recycle Bin" => "Переместить в корзину",
        "Move {project} and all its files to the Recycle Bin?" => {
            "Переместить проект «{project}» и все его файлы в корзину?"
        }
        "Requires the Windows Recycle Bin" => "Требуется корзина Windows",
        "Cancel" => "Отмена",
        "File" => "Файл",
        "Edit" => "Правка",
        "Tools" => "Инструменты",
        "New Scene" => "Новая сцена",
        "New Scene..." => "Новая сцена…",
        "Open Scene" => "Открыть сцену",
        "Save Scene (Ctrl+S)" => "Сохранить сцену (Ctrl+S)",
        "Save Scene · Ctrl+S" => "Сохранить сцену · Ctrl+S",
        "Save Scene As" => "Сохранить сцену как",
        "Save Scene As..." => "Сохранить сцену как…",
        "Scene Name:" => "Имя сцены",
        "Save" => "Сохранить",
        "Quit" => "Выход",
        "Undo" => "Отменить",
        "Redo" => "Повторить",
        "Undo · Ctrl+Z" => "Отменить · Ctrl+Z",
        "Redo · Ctrl+Shift+Z" => "Повторить · Ctrl+Shift+Z",
        "Duplicate" => "Дублировать",
        "Duplicate (Ctrl+D)" => "Дублировать (Ctrl+D)",
        "Delete" => "Удалить",
        "Delete (Del)" => "Удалить (Del)",
        "Remove" => "Удалить",
        "Reload Project" => "Перезагрузить проект",
        "Reload Scene" => "Перезагрузить сцену",
        "Open Project Folder" => "Открыть папку проекта",
        "Export Game" => "Экспорт игры",
        "Export Game..." => "Экспорт игры…",
        "Builds a standalone Desktop executable, Web (WASM) bundle, or Android APK Gradle project." => {
            "Собирает игру для ПК, веба (WASM) или Android (проект Gradle)."
        }
        "Sprite Editor" => "Редактор спрайтов",
        "SFX Studio" => "Студия звуков",
        "Play" => "Запуск",
        "Play (Space)" => "Запуск (Пробел)",
        "Resume" => "Продолжить",
        "Pause" => "Пауза",
        "Stop" => "Стоп",
        "Stop and return to Scene" => "Остановить и вернуться к сцене",
        "Advance one frame and pause" => "Перейти на один кадр и поставить на паузу",
        "Editing" => "Редактирование",
        "Playing" => "Запущено",
        "Paused" => "На паузе",
        "Tick" => "Такт",
        "Audio: OK" => "Звук работает",
        "Audio output unavailable" => "Вывод звука недоступен",
        "No Audio" => "Нет звука",
        "Scene" => "Сцена",
        "Game" => "Игра",
        "Hierarchy" => "Иерархия",
        "Inspector" => "Инспектор",
        "Console" => "Консоль",
        "Assets" => "Ресурсы",
        "Profiler" => "Профилировщик",
        "Script" => "Скрипт",
        "AI Activity" => "Действия ИИ",
        "AI Activity (Live)" => "Действия ИИ (в эфире)",
        "AI Agent Active" => "ИИ-агент активен",
        "Click to open AI Activity panel" => "Нажмите, чтобы открыть панель действий ИИ",
        "Collapse bottom panel" => "Свернуть нижнюю панель",
        "Expand bottom panel" => "Развернуть нижнюю панель",
        "Clear console" => "Очистить консоль",
        "Clear AI activity" => "Очистить действия ИИ",
        "Filter AI actions..." => "Фильтр действий ИИ…",
        "Filter logs…" => "Фильтр сообщений…",
        "Ctrl+F to search, Enter to select the first result, Esc to clear.\nCombine #42, tag:player, active:false, type:camera.\nTypes: camera, mesh, sprite, folder, ui, tilemap, particles, entity." => "Ctrl+F: поиск, Enter: выбрать первый объект, Esc: сбросить.\nФильтры: #42, tag:player, active:false, type:camera.\nТипы: camera, mesh, sprite, folder, ui, tilemap, particles, entity.",
        "No entities" => "Объектов нет",
        "No matching entities" => "Объекты не найдены",
        "Filter entities…" => "Фильтр объектов…",
        "Add Object" => "Добавить объект",
        "All" => "Все",
        "Basic" => "Базовые",
        "Lights" => "Свет",
        "Folder / Group" => "Папка / группа",
        "Empty" => "Пустой объект",
        "Sprite" => "Спрайт",
        "Particles" => "Частицы",
        "TileMap" => "Карта тайлов",
        "Label" => "Надпись",
        "Progress Bar" => "Индикатор",
        "Button" => "Кнопка",
        "HBox Layout" => "Разметка в ряд",
        "VBox Layout" => "Разметка в столбец",
        "Margin Box" => "Контейнер с полями",
        "Scroll Box" => "Прокрутка",
        "Grid Box" => "Контейнер-сетка",
        "Slider" => "Ползунок",
        "Toggle" => "Переключатель",
        "Text Input" => "Поле ввода",
        "Cube" => "Куб",
        "Plane" => "Плоскость",
        "Sphere" => "Сфера",
        "Capsule" => "Капсула",
        "Cylinder" => "Цилиндр",
        "Torus" => "Тор",
        "GLTF Model" => "Модель glTF",
        "Sun Light" => "Солнечный свет",
        "Point Light" => "Точечный свет",
        "Add Child" => "Добавить дочерний объект",
        "Add Component" => "Добавить компонент",
        "All components are attached" => "Все компоненты уже добавлены",
        "Search Sprite, Cube, UI Button, Light..." => "Поиск спрайта, куба, кнопки, света…",
        "No matching objects" => "Объекты не найдены",
        "Unparent" => "Отвязать от родителя",
        "Parent" => "Родитель",
        "Transform" => "Трансформация",
        "Camera" => "Камера",
        "Editor camera" => "Камера редактора",
        "Camera bounds" => "Границы камеры",
        "Grid" => "Сетка",
        "Grid:" => "Сетка",
        "Colliders" => "Коллайдеры",
        "Snap to grid" => "Привязка к сетке",
        "Switch to Ortho2D" => "Переключиться в 2D",
        "3D Local Axes" => "Локальные оси 3D",
        "3D Snap" => "Привязка в 3D",
        "Reset zoom" => "Сбросить масштаб",
        "Fullscreen" => "Полноэкранный режим",
        "Clear" => "Очистить",
        "Enabled" => "Включено",
        "Name:" => "Имя",
        "Type:" => "Тип",
        "Text:" => "Текст",
        "Path:" => "Путь",
        "Size:" | "Size: " => "Размер ",
        "Color:" => "Цвет",
        "Tint:" => "Оттенок",
        "Clear Color" => "Цвет фона",
        "Base Color:" => "Основной цвет",
        "Shadow Tint" => "Цвет тени",
        "Shadow" => "Тень",
        "Outline" | "Outline:" | "Outline: " => "Обводка",
        "Material:" => "Материал",
        "Flip X" => "Отразить по X",
        "Flip Y" => "Отразить по Y",
        "Layers" => "Слои",
        "Layer: " => "Слой ",
        "Fade " => "Переход ",
        "Opacity" => "Непрозрачность",
        "Local" => "Локально",
        "World" => "Глобально",
        "Additive" => "Сложение",
        "Auto-play" => "Автовоспроизведение",
        "Loop" => "Повтор",
        "Ping-Pong" => "Туда-обратно",
        "Active" | "Active:" => "Активно",
        "Frame:" | "Frame: " => "Кадр ",
        "+ Frame" => "+ Кадр",
        "+ Clip" => "+ Клип",
        "+ Folder" => "+ Папка",
        "+ Scene" => "+ Сцена",
        "+ Script" => "+ Скрипт",
        "+ Sprite" => "+ Спрайт",
        "Edit Script" => "Изменить скрипт",
        "Script (Rhai)" => "Скрипт (Rhai)",
        "No script open" => "Скрипт не открыт",
        "Open a .rhai script from Assets or Inspector to edit it here." => {
            "Откройте скрипт .rhai через ресурсы или инспектор."
        }
        "Save & Reload (Ctrl+S)" => "Сохранить и перезагрузить (Ctrl+S)",
        "Find (Ctrl+F)" => "Найти (Ctrl+F)",
        "Find:" => "Поиск",
        "Case sensitive" => "С учётом регистра",
        "Next" => "Далее",
        "Prev" => "Назад",
        "Close tab" => "Закрыть вкладку",
        "Open PNG..." => "Открыть PNG…",
        "Save PNG" => "Сохранить PNG",
        "No PNGs in assets/textures" => "В assets/textures нет PNG",
        "Symmetry X" => "Симметрия по X",
        "Mirror L->R" => "Отразить слева направо",
        "Pick " => "Пипетка ",
        "Import PNG, WAV, OGG, TTF, OTF files (or drag-and-drop onto window)" => {
            "Импорт PNG, WAV, OGG, TTF и OTF. Файлы можно перетащить в окно."
        }
        "Drop PNG / WAV / OGG / TTF / OTF to import into project assets/" => {
            "Перетащите PNG, WAV, OGG, TTF или OTF для импорта в assets/"
        }
        "Open .sfx.ron..." => "Открыть .sfx.ron…",
        "Save .sfx.ron" => "Сохранить .sfx.ron",
        "Save WAV" => "Сохранить WAV",
        "Save x4 WAV" => "Сохранить 4 WAV",
        "No .sfx.ron files in project" => "В проекте нет файлов .sfx.ron",
        "Open in SFX Studio" => "Открыть в студии звуков",
        "Click waveform or press Space to play" => {
            "Нажмите на осциллограмму или клавишу Пробел для прослушивания"
        }
        "Click to preview, double-click or right-click to edit in SFX Studio" => {
            "Щелчок для прослушивания. Двойной щелчок или правая кнопка открывает студию звуков."
        }
        "General" => "Основные",
        "Window & UI" => "Окно и интерфейс",
        "Window:" => "Окно",
        "UI Reference:" => "Базовый размер интерфейса",
        "Startup & Loading" => "Запуск и загрузка",
        "Enable Startup Screen" => "Показывать заставку",
        "Show Title" => "Показывать заголовок",
        "Skippable" => "Можно пропустить",
        "Logo:" => "Логотип",
        "Animation:" => "Анимация:",
        "Morphing Emblem" => "Морфинг эмблемы",
        "Minimal Sweep" => "Минимальный штрих",
        "Cinematic Fade" => "Кинематографичный",
        "None" => "Нет",
        "Logo Path:" => "Путь к логотипу",
        "Icon Path:" => "Путь к значку",
        "Subtitle:" => "Подзаголовок",
        "Fade Out (s):" => "Затухание (с)",
        "Min Hold (s):" => "Минимум (с)",
        "Input Map" => "Управление",
        "Add Action" => "Добавить действие",
        "keys (e.g. e, space)" => "клавиши (например, e, space)",
        "Save project.ron" => "Сохранить project.ron",
        "Start Scene:" => "Начальная сцена",
        "Default View:" => "Вид по умолчанию",
        "Default Font:" => "Шрифт по умолчанию",
        "Physics" => "Физика",
        "Fixed DT:" => "Шаг симуляции",
        "Gravity:" => "Гравитация",
        "Mass: " => "Масса ",
        "Friction: " => "Трение ",
        "Restitution: " => "Упругость ",
        "Post-Processing" => "Постобработка",
        "2D Lighting" => "Освещение 2D",
        "Enable 2D Lightmap" => "Включить карту освещения 2D",
        "3D Environment & Sky" => "Окружение и небо 3D",
        "Global / 3D Light" => "Глобальный свет / 3D",
        "Cast Shadows" => "Отбрасывает тени",
        "Recv Shadows" => "Принимает тени",
        "Fog" | "Fog:" => "Туман",
        "Exposure: " => "Экспозиция ",
        "Brightness" => "Яркость",
        "Clear Tiles" => "Очистить тайлы",
        "Tile Palette (click to paint):" => "Палитра тайлов",
        "Solid IDs:" => "ID непроходимых тайлов",
        "Version:" => "Версия",
        "Output:" => "Папка вывода",
        "Target:" => "Платформа",
        "Native" => "ПК",
        "Package ID:" => "Идентификатор пакета",
        "(All)" => "(Все)",
        "(None)" => "(Нет)",
        "Studio" => "Студия",
        "Asset Studio" => "Студия ассетов",
        "Generate 2D art, 3D models, SFX, and music without creating a game project." => {
            "Генерируйте 2D-арт, 3D-модели, звуки и музыку без создания игрового проекта."
        }
        "Export Folder:" => "Папка экспорта:",
        "All Generators" => "Все генераторы",
        "Pixel 2D" => "Пиксель 2D",
        "Vector/SDF 2D" => "Вектор/SDF 2D",
        "3D Model" => "3D-модель",
        "SFX" => "Звуки SFX",
        "Music" => "Музыка",
        "Pixel Sprite 2D" => "Пиксельные спрайты 2D",
        "Draw indexed pixel art & spritesheets and export PNG without a project." => {
            "Рисуйте пиксель-арт и спрайтшиты и экспортируйте PNG без проекта."
        }
        "Vector / SDF 2D Art" => "Векторный / SDF 2D-арт",
        "Author smooth-union SDF illustrations, gradients, cel/bevel shading, and SSAA PNGs." => {
            "Создавайте SDF-иллюстрации, градиенты, cel/bevel-шейдинг и SSAA PNG."
        }
        "3D Model (.glb)" => "3D-модель (.glb)",
        "Write or tweak .model3d.rhai procedural 3D scripts with interactive studio preview." => {
            "Пишите и настраивайте процедурные 3D-скрипты .model3d.rhai с 3D-превью."
        }
        "SFX Synthesizer" => "Синтезатор звуков",
        "Generate layered sound effects, variations, and waveforms to WAV or .sfx.ron." => {
            "Генерируйте многослойные звуковые эффекты и вариации в WAV или .sfx.ron."
        }
        "Music Tracker" => "Музыкальный трекер",
        "Compose seamless looping chiptune, ambient, boss, or cozy tracks to WAV." => {
            "Создавайте бесшовные музыкальные лупы разных жанров в WAV."
        }
        "Open Sprite Editor" => "Открыть редактор спрайтов",
        "Open Full SFX Studio" => "Открыть полную студию SFX",
        "The pixel sprite & animation editor saves standalone PNGs directly into your Export Folder or any chosen path." => {
            "Редактор пиксельных спрайтов сохраняет PNG напрямую в папку экспорта или любой выбранный путь."
        }
        "Default Sprite Folder" => "Папка спрайтов по умолчанию",
        "Quick SFX Generator" => "Быстрый генератор SFX",
        "Preset:" => "Пресет:",
        "Style:" => "Стиль:",
        "Modern" => "Современный",
        "Retro" => "Ретро",
        "Randomize" => "Случайный",
        "Export WAV As..." => "Экспорт WAV как…",
        "Export As..." => "Экспорт как…",
        "Template:" => "Шаблон:",
        "Palette:" => "Палитра:",
        "Render" => "Рендер",
        "Export PNG As..." => "Экспорт PNG как…",
        "Save .art.ron" => "Сохранить .art.ron",
        "Preview" => "Предпросмотр",
        "Load .rhai..." => "Открыть .rhai…",
        "Triangles:" => "Треугольники:",
        "Build & Preview 3D" => "Собрать и превью 3D",
        "Save .glb" => "Сохранить .glb",
        "Export .glb As..." => "Экспорт .glb как…",
        "Save .model3d.rhai" => "Сохранить .model3d.rhai",
        "3D Viewport" => "3D-вьюпорт",
        "Reset View" => "Сбросить вид",
        "Click 'Build & Preview 3D'" => "Нажмите «Собрать и превью 3D»",
        "Genre Preset:" => "Жанр:",
        "Root:" => "Тоника:",
        "Scale:" => "Лад:",
        "Bars:" => "Такты:",
        "Energy:" => "Энергия:",
        "Seamless Loop" => "Бесшовный цикл",
        "Volume:" => "Громкость:",
        "Generate & Play" => "Создать и играть",
        "Save .wav" => "Сохранить .wav",
        "Export .wav As..." => "Экспорт .wav как…",
        "Save .music.ron" => "Сохранить .music.ron",
        "Edit Custom .music.ron" => "Свой .music.ron",
        "Sync RON from Preset" => "Обновить RON из пресета",
        "(Empty folder)" => "(Папка пуста)",
        "Timeline" => "Таймлайн",
        "Dopesheet" => "Ключи (Dopesheet)",
        "Curve Graph" => "График кривых",
        "Restore Base" => "Сброс превью",
        "Len: " => "Длина: ",
        "Key Selected" => "Ключ объекта",
        "Rhai DSL" => "Rhai DSL",
        "Load" => "Загрузить",
        "Export Video" => "Экспорт видео",
        "Sequence Rhai DSL" => "Rhai-скрипт секвенции",
        "Compile Sequence" => "Скомпилировать секвенцию",
        "Compiled Rhai sequence." => "Rhai-секвенция скомпилирована.",
        "Keyframe:" => "Ключевой кадр:",
        "Curve" => "Кривая",
        "Select a Property track in Dopesheet to edit its curve." => "Выберите Property-дорожку в Dopesheet для редактирования кривой.",
        "Graph Editor supports numeric/vector Property tracks." => "Редактор кривых поддерживает числовые и векторные Property-дорожки.",
        "No numeric keyframes on selected track." => "На выбранной дорожке нет числовых ключей.",
        "Export Video / Image Sequence" => "Экспорт видео / секвенции кадров",
        "Format:" => "Формат:",
        "PNG Sequence" => "PNG-секвенция",
        "ffmpeg not found on PATH — use PNG Sequence or GIF, or install ffmpeg." => "ffmpeg не найден в PATH — используйте PNG-секвенцию или GIF, либо установите ffmpeg.",
        "Resolution:" => "Разрешение:",
        "Full Sequence Duration" => "Вся длительность секвенции",
        "Start: " => "Начало: ",
        "End: " => "Конец: ",
        "Motion Blur Samples:" => "Семплы Motion Blur:",
        "Shutter: " => "Затвор: ",
        "Quality (CRF)" => "Качество (CRF)",
        "Transparent 2D Alpha" => "Прозрачный альфа-канал (2D)",
        "Render Export" => "Рендерить и сохранить",
        "Close" => "Закрыть",
        "Motion Design 2D" => "Моушн-дизайн 2D",
        "3D Clip Studio" => "3D-клип и синематик",
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_ui_and_keeps_unknown_strings() {
        set_language(Language::Russian);
        assert_eq!(tr("Scene"), "Сцена");
        assert_eq!(tr("custom/path.ron"), "custom/path.ron");
        set_language(Language::English);
        assert_eq!(tr("Scene"), "Scene");
    }

    #[test]
    fn older_settings_receive_defaults_and_russian_round_trips() {
        let mut settings: crate::config::EditorSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.language, Language::English);
        #[cfg(windows)]
        assert!(settings.check_updates);
        settings.language = Language::Russian;
        let encoded = serde_json::to_string(&settings).unwrap();
        let decoded: crate::config::EditorSettings = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.language, Language::Russian);
    }
}
