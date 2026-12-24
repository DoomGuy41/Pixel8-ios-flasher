"""iOS' languages, and how its settings write them. (Proven on the phone for fr-FR and fr_FR.)"""
# what iOS 26.6.2's own screens are in, as iOS names them: SpringBoard's .lproj folders (en_IN, es_US and the other countries' variants are left to the region)
IOS = ('ar', 'bg', 'bn', 'ca', 'cs', 'da', 'de', 'el', 'en', 'en-AU', 'en-GB', 'es', 'es-419', 'fi', 'fr', 'fr-CA', 'gu', 'he', 'hi', 'hr', 'hu', 'id', 'it', 'ja', 'kk', 'kn', 'ko',
       'lt', 'ml', 'mr', 'ms', 'nb', 'nl', 'or', 'pa', 'pl', 'pt-BR', 'pt-PT', 'ro', 'ru', 'sk', 'sl', 'sv', 'ta', 'te', 'th', 'tr', 'uk', 'ur', 'vi', 'zh-Hans', 'zh-Hant', 'zh-Hant-HK')
NAMES = dict(zip(IOS, '''العربية|Български|বাংলা|Català|Čeština|Dansk|Deutsch|Ελληνικά|English|English (Australia)|English (UK)|Español|Español (Latinoamérica)|Suomi|Français|Français (Canada)|ગુજરાતી|עברית|हिन्दी|Hrvatski|Magyar|Bahasa Indonesia|Italiano|日本語|Қазақ тілі|ಕನ್ನಡ|한국어|Lietuvių|മലയാളം|मराठी|Bahasa Melayu|Norsk bokmål|Nederlands|ଓଡ଼ିଆ|ਪੰਜਾਬੀ|Polski|Português (Brasil)|Português (Portugal)|Română|Русский|Slovenčina|Slovenščina|Svenska|தமிழ்|తెలుగు|ไทย|Türkçe|Українська|اردو|Tiếng Việt|简体中文|繁體中文（台灣）|繁體中文（香港）'''.split('|')))
assert len(NAMES) == len(IOS) == 53
FOLDERS = {'nb': 'no', 'pt-BR': 'pt', 'zh-Hans': 'zh_CN', 'zh-Hant': 'zh_TW', 'zh-Hant-HK': 'zh_HK'}      # ... where the folder has another name


def settings(language, region):
    """(AppleLanguages, AppleLocale) of a language of IOS in a region ('FR')"""
    if language not in IOS or len(region) != 2 or not (region.isascii() and region.isalpha() and region.isupper()):
        raise ValueError(f'{language}, {region}')
    parts = language.split('-')
    own = len(parts) > 1 and parts[-1] not in ('Hans', 'Hant')              # (the language names its country already)
    first = language if own else f'{language}-{region}'
    script = [p for p in parts[1:] if p in ('Hans', 'Hant')]
    return [first] + (['en-US'] if first != 'en-US' else []), '-'.join(parts[:1] + script) + '_' + region


def nearest(language, script='', region=''):
    """the language of IOS for a computer's own ('fr', '', 'CA'); English if iOS has none"""
    language = {'no': 'nb', 'nn': 'nb', 'iw': 'he', 'in': 'id'}.get(language, language)
    if language == 'zh':
        return 'zh-Hant-HK' if region in ('HK', 'MO') else 'zh-Hant' if script == 'Hant' or region == 'TW' else 'zh-Hans'
    if language == 'pt':
        return 'pt-BR' if region in ('BR', '') else 'pt-PT'
    if language == 'es' and region not in ('ES', ''):
        return 'es-419'
    if f'{language}-{region}' in IOS:
        return f'{language}-{region}'
    return language if language in IOS else 'en'
