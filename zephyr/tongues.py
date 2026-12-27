import re
import unicodedata

NAMES = {
    "English": "en", "French": "fr", "German": "de", "Italian": "it", "Spanish": "es", "Portuguese": "pt", "Greek": "el", "Dutch": "nl",
    "Polish": "pl", "Mandarin": "zh", "Japanese": "ja", "Korean": "ko", "Vietnamese": "vi", "Arabic": "ar",
}
ANSWERS = {
    "French": ("oui|ouais|d'accord|vas-y|allez-y|envoie|c'est bon", "non|n'envoie pas|annule", "arrête|arrête-toi|stop"),
    "German": ("ja|jawohl|okay|mach das|mach es|genau|senden", "nein|nicht senden|abbrechen", "stopp|halt|hör auf|stop"),
    "Italian": ("sì|si|va bene|certo|vai|invia|fallo", "no|non inviare|annulla", "fermati|ferma|basta|stop"),
    "Spanish": ("sí|si|vale|claro|de acuerdo|adelante|envíalo|hazlo", "no|no lo envíes|cancela", "para|detente|alto|basta|stop"),
    "Portuguese": ("sim|claro|pode ser|está bem|envia|pode enviar", "não|não envies|cancela", "para|pare|chega|stop"),
    "Greek": ("ναι|εντάξει|στείλε το|κάν' το", "όχι|ακύρωσε", "σταμάτα|στοπ"),
    "Dutch": ("ja|oké|doe maar|prima|verstuur het", "nee|niet versturen|annuleer", "stop|hou op"),
    "Polish": ("tak|dobrze|jasne|wyślij|zrób to", "nie|nie wysyłaj|anuluj", "stop|przestań|zatrzymaj się"),
    "Mandarin": ("是|是的|好|好的|可以|发送|对", "不|不要|不是|取消|别发", "停|停止|停下|停下来"),
    "Japanese": ("はい|うん|ええ|いいよ|いいです|お願いします|送って", "いいえ|いや|だめ|やめて|キャンセル", "止まって|ストップ|止めて|やめて"),
    "Korean": ("네|예|응|그래|좋아|보내|해 줘", "아니|아니요|아니오|취소|보내지 마", "멈춰|그만|중지|스톱"),
    "Vietnamese": ("có|vâng|dạ|được|đồng ý|gửi đi", "không|đừng gửi|hủy", "dừng lại|dừng|ngừng"),
    "Arabic": ("نعم|أجل|حسنا|موافق|أرسل", "لا|لا ترسل|إلغاء", "توقف|قف"),
}
now = "English"


def bare(text):
    said = unicodedata.normalize("NFKC", text).casefold().replace("\u2019", "'")
    return " ".join(re.sub(r"[^\w' \-]", " ", said, flags=re.UNICODE).split())


def among(text, place):
    known = ANSWERS.get(now)
    return bool(known) and bare(text) in {bare(one) for one in known[place].split("|")}


def verdict(text):
    return "no" if among(text, 1) else "yes" if among(text, 0) else ""


def stops(text):
    return among(text, 2)
