// SPDX-License-Identifier: GPL-3.0-only
//! Texts missing from the game: names of the options added by this player.
const LANGS: [&str; 15] = ["en", "ja", "zh-hans", "zh-hant", "ko", "ru", "fr", "de", "es", "es-419", "it", "pt-br", "pl", "tr", "th"];
const WORDS: [(&str, [&str; 15]); 13] = [
    ("PHONE_TAB", ["Phone Settings", "スマホ設定", "手机设置", "手機設定", "휴대폰 설정", "Настройки телефона", "Paramètres du téléphone", "Handy-Einstellungen", "Ajustes del teléfono", "Ajustes del teléfono", "Impostazioni telefono", "Configurações do celular", "Ustawienia telefonu", "Telefon Ayarları", "ตั้งค่าโทรศัพท์"]),
    ("PHONE_TEXT", ["Change touch controls and picture options.", "タッチ操作と画面の設定を変更します。", "更改触控和画面选项。", "變更觸控和畫面選項。", "터치 조작과 화면 옵션을 변경합니다.", "Изменить сенсорное управление и параметры изображения.", "Modifier les commandes tactiles et l'image.", "Touch-Steuerung und Bildoptionen ändern.", "Cambiar los controles táctiles y la imagen.", "Cambiar los controles táctiles y la imagen.", "Modifica i comandi touch e l'immagine.", "Alterar os controles de toque e a imagem.", "Zmień sterowanie dotykowe i opcje obrazu.", "Dokunmatik kontrolleri ve görüntüyü değiştir.", "เปลี่ยนการควบคุมแบบสัมผัสและภาพ"]),
    ("PHONE_MOVE", ["Movement", "移動操作", "移动方式", "移動方式", "이동 조작", "Движение", "Déplacement", "Bewegung", "Movimiento", "Movimiento", "Movimento", "Movimento", "Ruch", "Hareket", "การเคลื่อนที่"]),
    ("PHONE_STICK", ["Joystick", "スティック", "摇杆", "搖桿", "조이스틱", "Джойстик", "Joystick", "Joystick", "Joystick", "Joystick", "Joystick", "Joystick", "Joystick", "Joystick", "จอยสติ๊ก"]),
    ("PHONE_CROSS", ["D-pad", "十字キー", "方向键", "方向鍵", "방향 패드", "Крестовина", "Croix directionnelle", "Steuerkreuz", "Cruceta", "Cruceta", "Croce direzionale", "Direcional", "Krzyżak", "Yön tuşları", "ปุ่มทิศทาง"]),
    ("PHONE_BACK", ["Back Button on Screen", "画面に「戻る」ボタン", "屏幕返回按钮", "螢幕返回按鈕", "화면 뒤로 버튼", "Кнопка «Назад»", "Bouton Retour à l'écran", "Zurück-Taste anzeigen", "Botón Atrás en pantalla", "Botón Atrás en pantalla", "Tasto Indietro su schermo", "Botão Voltar na tela", "Przycisk Wstecz", "Ekranda Geri tuşu", "ปุ่มย้อนกลับบนจอ"]),
    ("PHONE_ACT", ["E Button on Screen", "画面に「E」ボタン", "屏幕 E 按钮", "螢幕 E 按鈕", "화면 E 버튼", "Кнопка «E»", "Bouton E à l'écran", "E-Taste anzeigen", "Botón E en pantalla", "Botón E en pantalla", "Tasto E su schermo", "Botão E na tela", "Przycisk E", "Ekranda E tuşu", "ปุ่ม E บนจอ"]),
    ("PHONE_LOOK", ["Level Color Filter", "レベルごとの色演出", "关卡色彩滤镜", "關卡色彩濾鏡", "레벨 색상 필터", "Цветовой фильтр уровней", "Filtre de couleur des niveaux", "Farbfilter der Level", "Filtro de color de nivel", "Filtro de color de nivel", "Filtro colore dei livelli", "Filtro de cor dos níveis", "Filtr kolorów poziomów", "Bölüm renk filtresi", "ฟิลเตอร์สีของเลเวล"]),
    ("PHONE_SHADOW", ["Shadows", "影", "阴影", "陰影", "그림자", "Тени", "Ombres", "Schatten", "Sombras", "Sombras", "Ombre", "Sombras", "Cienie", "Gölgeler", "เงา"]),
    ("PHONE_MIRROR", ["Reflections", "反射", "反射", "反射", "반사", "Отражения", "Reflets", "Spiegelungen", "Reflejos", "Reflejos", "Riflessi", "Reflexos", "Odbicia", "Yansımalar", "ภาพสะท้อน"]),
    ("PHONE_FPS", ["FPS Counter", "FPS表示", "FPS 计数器", "FPS 計數器", "FPS 표시", "Счётчик FPS", "Compteur de FPS", "FPS-Anzeige", "Contador de FPS", "Contador de FPS", "Contatore FPS", "Contador de FPS", "Licznik FPS", "FPS Sayacı", "ตัวนับ FPS"]),
    ("PHONE_AUTO", ["AUTOMATIC", "自動", "自动", "自動", "자동", "АВТО", "AUTOMATIQUE", "AUTOMATISCH", "AUTOMÁTICA", "AUTOMÁTICA", "AUTOMATICA", "AUTOMÁTICA", "AUTOMATYCZNA", "OTOMATİK", "อัตโนมัติ"]),
    ("PHONE_WIDE", ["16:9", "16:9", "16:9", "16:9", "16:9", "16:9", "16:9", "16:9", "16:9", "16:9", "16:9", "16:9", "16:9", "16:9", "16:9"]),
];
pub fn all(lang: &str) -> impl Iterator<Item = (String, String)> {
    let k = LANGS.iter().position(|l| *l == lang).unwrap_or(0);
    WORDS.iter().map(move |w| (w.0.to_string(), w.1[k].to_string()))
}
