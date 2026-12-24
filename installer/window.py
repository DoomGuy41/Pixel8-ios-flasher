#!/usr/bin/env python3
"""The installer's window. The work is done by engine.py in a process of its own (this program started with --engine), whose
progress comes as lines of JSON; the phone is phone.py's."""
import json, multiprocessing, os, signal, shutil, subprocess, sys, threading
HERE = getattr(sys, '_MEIPASS', None) or os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
STEPS = ('ios', 'devicetree', 'app', 'firmware', 'system files', 'libraries', 'cache', 'system', 'boot')
WELCOME, FILES, LANGUAGE, PHONE, PREPARE, INSTALL, DONE = PAGES = range(7)


def engine(args):
    """the child: --engine WORK KIT TOOLS PHONE IOS FACTORY BLOCKS ZONE LANGUAGE REGION"""
    if hasattr(os, 'setsid'):
        os.setsid()                         # (its whole family is stopped at once)
    from engine import Engine, Stop
    def say(**what):
        sys.__stdout__.write(json.dumps(what) + '\n')
        sys.__stdout__.flush()
    work, kit, tools, phone, ios, factory, blocks, zone, language, region = args
    try:
        a, b = Engine(kit, tools, work, phone, ios, factory or None, int(blocks), zone, (language, region), lambda step, part: say(step=step, part=part)).run()
        say(userdata=a, boot=b)
    except Stop as e:
        say(stop=e.key, values=e.values)
    except OSError as e:
        say(stop='e_other', values={'why': f'{e.strerror or e}' + (f' ({e.filename})' if e.filename else '')})
    except Exception:
        import traceback
        say(stop='e_other', values={'why': traceback.format_exc().strip().splitlines()[-1]}, trace=traceback.format_exc())


def gui():
    from PySide6.QtCore import QLocale, QObject, QPoint, QProcess, QSettings, QStandardPaths, Qt, QTimer, QTimeZone, Signal
    from PySide6.QtGui import QPainter, QPen
    from PySide6.QtWidgets import (QApplication, QCheckBox, QComboBox, QFileDialog, QFrame, QHBoxLayout, QLabel, QLineEdit, QMessageBox, QPlainTextEdit, QProgressBar,
                                   QPushButton, QRadioButton, QStackedWidget, QVBoxLayout, QWidget)
    import engine as E, languages, phone, texts
    STYLE = '''
    QWidget { background: #f6f5f2; color: #23211d; font-size: 14px; }
    #side { background: #23211d; } #side QLabel { background: transparent; color: #8f8a80; font-size: 14px; }
    #side QLabel[now="true"] { color: #ffffff; font-weight: 600; } #side QLabel[past="true"] { color: #c9c4b8; } #side #name { color: #ffffff; font-size: 18px; font-weight: 600; }
    #head { font-size: 26px; font-weight: 600; } #soft { color: #6b665c; } #bad { color: #a3341f; } #good { color: #2c6b3f; font-weight: 600; }
    #card { background: #ffffff; border: 1px solid #e2dfd7; border-radius: 8px; } #card QLabel, #card QRadioButton, #card QCheckBox { background: transparent; } #cardhead { font-weight: 600; }
    QPushButton { background: #ffffff; border: 1px solid #cfcbc0; border-radius: 6px; padding: 8px 18px; } QPushButton:hover { border-color: #8f8a80; }
    QPushButton:focus { border: 2px solid #c25a2b; padding: 7px 17px; } QPushButton:disabled { color: #a8a397; background: #efede8; }
    QPushButton#main { background: #c25a2b; border-color: #c25a2b; color: #ffffff; font-weight: 600; } QPushButton#main:hover { background: #a94c22; } QPushButton#main:disabled { background: #dfc3b4; border-color: #dfc3b4; }
    QPushButton#main:focus { border: 2px solid #23211d; }
    QRadioButton, QCheckBox { spacing: 9px; } QRadioButton::indicator, QCheckBox::indicator { width: 15px; height: 15px; background: #ffffff; border: 1px solid #8f8a80; }
    QRadioButton::indicator { border-radius: 8px; } QCheckBox::indicator { border-radius: 3px; } QRadioButton::indicator:focus, QCheckBox::indicator:focus { border: 2px solid #c25a2b; width: 13px; height: 13px; }
    QRadioButton::indicator:checked { background: qradialgradient(cx:0.5, cy:0.5, radius:0.5, fx:0.5, fy:0.5, stop:0 #c25a2b, stop:0.55 #c25a2b, stop:0.65 #ffffff, stop:1 #ffffff); border-color: #c25a2b; }
    QCheckBox::indicator:checked { background: qradialgradient(cx:0.5, cy:0.5, radius:0.7, fx:0.5, fy:0.5, stop:0 #c25a2b, stop:0.6 #c25a2b, stop:0.7 #ffffff, stop:1 #ffffff); border-color: #c25a2b; }
    QComboBox { background: #ffffff; border: 1px solid #cfcbc0; border-radius: 6px; padding: 7px 10px; } QComboBox:focus { border-color: #c25a2b; } QComboBox::drop-down { border: 0; width: 26px; background: transparent; } QComboBox QAbstractItemView { background: #ffffff; selection-background-color: #c25a2b; selection-color: #ffffff; }
    #side QComboBox { background: #35322c; border-color: #4a463e; color: #ffffff; } #side QComboBox:disabled { color: #8f8a80; } #side QComboBox QAbstractItemView { background: #35322c; color: #ffffff; } #small { font-size: 12px; }
    QLineEdit, QPlainTextEdit { background: #ffffff; border: 1px solid #cfcbc0; border-radius: 6px; padding: 7px; }
    QProgressBar { background: #e2dfd7; border: 0; border-radius: 4px; height: 8px; } QProgressBar::chunk { background: #c25a2b; border-radius: 4px; }
    '''
    app = QApplication(sys.argv[:1])
    app.setApplicationName('HakiOS-Pixel8-Installer')
    app.setStyleSheet(STYLE)
    settings, computer = QSettings(QSettings.Format.IniFormat, QSettings.Scope.UserScope, 'HakiOS', 'Pixel8-Installer'), QLocale.system()
    first = os.environ.get('HAKIOS_LANG') or settings.value('language') or computer.name()[:2]
    T = {}                                  # the words in use: speak() changes them all at once
    def speak(code):
        T.clear()
        T.update(texts.LANGUAGES.get(code, texts.EN), code=code if code in texts.LANGUAGES else 'en')
        app.setApplicationDisplayName(T['title'])
    speak(first)
    shown = []                              # the window (another one takes its place when the language changes)
    zone = bytes(QTimeZone.systemTimeZoneId()).decode() or 'UTC'
    data = QStandardPaths.writableLocation(QStandardPaths.StandardLocation.AppDataLocation)
    kit = os.environ.get('HAKIOS_KIT') or next((k for k in (os.path.join(HERE, 'kit'), os.path.join(os.path.dirname(os.path.abspath(sys.executable)), 'kit')) if os.path.isdir(k)), '')
    def complete():
        return bool(kit) and os.path.isfile(os.path.join(kit, 'version'))
    tools = os.environ.get('HAKIOS_TOOLS') or os.path.join(HERE, 'native')

    def label(text='', name=None, parent=None):
        w = QLabel(text, parent)
        w.setWordWrap(True)
        w.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        if name:
            w.setObjectName(name)
        return w

    def card(*widgets):
        f = QFrame()
        f.setObjectName('card')
        v = QVBoxLayout(f)
        v.setContentsMargins(18, 14, 18, 14)
        v.setSpacing(9)
        for w in widgets:
            v.addLayout(w) if isinstance(w, QHBoxLayout) else v.addWidget(w)
        return f

    class List(QComboBox):                  # (the style sheet takes the arrow away)
        def paintEvent(self, event):
            super().paintEvent(event)
            p = QPainter(self)
            p.setRenderHint(QPainter.RenderHint.Antialiasing)
            p.setPen(QPen(self.palette().text().color(), 1.6))
            x, y = self.width() - 18, self.height() // 2 - 2
            p.drawPolyline([QPoint(x - 4, y), QPoint(x, y + 4), QPoint(x + 4, y)])

    class Bridge(QObject):                  # (threads speak to the window through these)
        said = Signal(object)

    class Window(QWidget):
        def __init__(self, before=None):
            super().__init__()
            self.setWindowTitle(T['title'])
            self.resize(900, 640)
            self.setMinimumSize(780, 560)
            self.fastboot = self.phone = self.info = self.images = self.made_for = self.child = self.why = None
            self.busy = False               # a question to the phone is under way
            self.writing = False            # the phone is being written: the window stays
            row = QHBoxLayout(self)
            row.setContentsMargins(0, 0, 0, 0)
            row.setSpacing(0)
            side = QFrame()
            side.setObjectName('side')
            side.setFixedWidth(220)
            v = QVBoxLayout(side)
            v.setContentsMargins(24, 28, 20, 24)
            v.setSpacing(14)
            v.addWidget(label(T['title'], 'name'))
            v.addSpacing(18)
            self.marks = [label(T[k]) for k in ('s_welcome', 's_files', 's_language', 's_phone', 's_prepare', 's_install', 's_done')]
            for m in self.marks:
                v.addWidget(m)
            v.addStretch()
            small = label(T['tool_language'])
            small.setObjectName('small')
            v.addWidget(small)
            self.speaks = List()
            for code, t in texts.LANGUAGES.items():
                self.speaks.addItem(t['name'], code)
            self.speaks.setCurrentIndex(self.speaks.findData(T['code']))
            self.speaks.setAccessibleName(T['tool_language'])
            self.speaks.activated.connect(self.on_speak)
            v.addWidget(self.speaks)
            row.addWidget(side)
            right = QVBoxLayout()
            right.setContentsMargins(36, 30, 36, 24)
            right.setSpacing(16)
            self.head = label('', 'head')
            right.addWidget(self.head)
            self.pages = QStackedWidget()
            right.addWidget(self.pages, 1)
            bar = QHBoxLayout()
            self.back, self.go = QPushButton(T['back']), QPushButton(T['next'])
            self.go.setObjectName('main')
            self.back.clicked.connect(self.on_back)
            self.go.clicked.connect(self.on_go)
            bar.addWidget(self.back)
            bar.addStretch()
            bar.addWidget(self.go)
            right.addLayout(bar)
            row.addLayout(right, 1)
            for page in (self.p_welcome, self.p_files, self.p_language, self.p_phone, self.p_prepare, self.p_install, self.p_done):
                self.pages.addWidget(page())
            self.timer = QTimer(self)
            self.timer.setInterval(1500)
            self.timer.timeout.connect(self.look)
            if before:
                self.take(before)
            else:
                self.show_page(WELCOME)

        def take(self, w):
            """another window's answers, in this one's language"""
            self.setGeometry(w.geometry())
            self.fastboot, self.phone, self.info, self.images = w.fastboot, w.phone, w.info, w.images
            self.made_for = w.made_for
            self.agree.setChecked(w.agree.isChecked())
            for a, b in ((self.ios_path, w.ios_path), (self.fac_path, w.fac_path), (self.work, w.work)):
                a.setText(b.text())
            for a, b in ((self.ios_own, w.ios_own), (self.fac_own, w.fac_own)):
                a.setChecked(b.isChecked())
            for a, b in ((self.os_language, w.os_language), (self.region, w.region)):
                a.setCurrentIndex(b.currentIndex())
            n = w.pages.currentIndex()
            if n == DONE:
                self.tidy.setEnabled(w.tidy.isEnabled())
                self.tidy.setText(T['tidy'].format(size=round(self.used() / 1e9)))
            self.show_page(PHONE if n == PREPARE and not self.images else n)        # (what stopped is not started again by itself)

        def on_speak(self):
            code = self.speaks.currentData()
            if code == T['code']:
                return
            speak(code)
            settings.setValue('language', code)
            self.timer.stop()
            shown.append(Window(self))
            shown[-1].show()
            self.hide()
            shown.remove(self)
            self.deleteLater()

        # ---- the pages
        def page(self, *widgets):
            w = QWidget()
            v = QVBoxLayout(w)
            v.setContentsMargins(0, 0, 0, 0)
            v.setSpacing(14)
            for x in widgets:
                v.addWidget(x)
            v.addStretch()
            return w

        def p_welcome(self):
            self.agree = QCheckBox(T['agree'])
            self.agree.toggled.connect(self.refresh)
            return self.page(label(T['welcome']), card(*(label('•  ' + T[f'warn{i}']) for i in range(1, 5))), self.agree, *([] if complete() else [label(T['no_kit'], 'bad')]))

        def p_files(self):
            def choice(title, web, file, pattern):
                a, b, path, button = QRadioButton(T[web]), QRadioButton(T[file]), QLineEdit(), QPushButton(T['browse'])
                a.setChecked(True)
                path.setReadOnly(True)
                def pick():
                    f, _ = QFileDialog.getOpenFileName(self, T[file], path.text(), pattern)
                    if f:
                        path.setText(f)
                        b.setChecked(True)
                        self.refresh()
                button.clicked.connect(pick)
                b.toggled.connect(self.refresh)
                line = QHBoxLayout()
                line.addWidget(path, 1)
                line.addWidget(button)
                return card(label(T[title], 'cardhead'), a, b, line), b, path
            c1, self.ios_own, self.ios_path = choice('ios', 'ios_web', 'ios_file', 'IPSW (*.ipsw)')
            c2, self.fac_own, self.fac_path = choice('fac', 'fac_web', 'fac_file', 'ZIP (*.zip)')
            self.work = QLineEdit(os.path.join(QStandardPaths.writableLocation(QStandardPaths.StandardLocation.HomeLocation), 'iOS-Pixel8'))
            self.work.textChanged.connect(self.refresh)
            button = QPushButton(T['browse'])
            def pick():
                d = QFileDialog.getExistingDirectory(self, T['folder'], os.path.dirname(self.work.text()))
                if d:
                    self.work.setText(d if os.path.basename(d) == 'iOS-Pixel8' else os.path.join(d, 'iOS-Pixel8'))
            button.clicked.connect(pick)
            line = QHBoxLayout()
            line.addWidget(self.work, 1)
            line.addWidget(button)
            self.room = label('', 'soft')
            return self.page(label(T['files']), c1, c2, card(label(T['folder'], 'cardhead'), line, self.room))

        def p_language(self):
            def choice(items, now, name):
                c = List()
                for text, code in items:
                    c.addItem(text, code)
                c.setCurrentIndex(max(c.findData(now), 0))
                c.setMaxVisibleItems(14)
                c.setAccessibleName(T[name])
                return c
            script = {QLocale.Script.TraditionalChineseScript: 'Hant'}.get(computer.script(), '')
            here = QLocale.territoryToCode(computer.territory())
            self.os_language = choice([(languages.NAMES[c] + ('' if c.startswith('en') else f' ({QLocale.languageToString(QLocale(c).language())})'), c) for c in languages.IOS], languages.nearest(computer.name().split('_')[0], script, here), 'os_language')
            places = {}
            for t in QLocale.Country:
                code = QLocale.territoryToCode(t)
                if len(code) == 2 and code.isalpha():
                    english, own = QLocale.territoryToString(t), QLocale(QLocale.Language.AnyLanguage, t).nativeTerritoryName()
                    places[code] = f'{own} ({english})' if own and own != english else english
            self.region = choice([(text, code) for code, text in sorted(places.items(), key=lambda p: QLocale.territoryToString(QLocale.codeToTerritory(p[0])))],
                                 here if here in places else 'US', 'region')
            return self.page(label(T['language']), card(label(T['os_language'], 'cardhead'), self.os_language, label(T['region'], 'cardhead'), self.region, label(T['zone'].format(zone=zone), 'soft')))

        def p_phone(self):
            self.phone_state, self.phone_more = label(T['waiting']), label('', 'soft')
            self.unlock = QPushButton(T['unlock'])
            self.unlock.clicked.connect(self.on_unlock)
            self.unlock.hide()
            line = QHBoxLayout()
            line.addWidget(self.unlock)
            line.addStretch()
            self.phone_more.setTextInteractionFlags(Qt.TextInteractionFlag.TextBrowserInteraction)
            self.phone_more.setOpenExternalLinks(True)
            return self.page(label(T['phone']), card(self.phone_state, self.phone_more, line))

        def p_prepare(self):
            self.lines = {}
            rows = []
            for s in STEPS:
                h = QHBoxLayout()
                a, b = label(T['p_' + s.replace(' ', '_')], 'soft'), label('', 'soft')
                b.setAlignment(Qt.AlignmentFlag.AlignRight)
                h.addWidget(a, 1)
                h.addWidget(b)
                self.lines[s] = (a, b)
                rows.append(h)
            self.bar = QProgressBar()
            self.bar.setTextVisible(False)
            self.trouble = label('', 'bad')
            self.trace = QPlainTextEdit()
            self.trace.setReadOnly(True)
            self.trace.hide()
            self.trace.setMaximumHeight(130)
            return self.page(label(T['prepare']), card(*rows), self.bar, self.trouble, self.trace)

        def p_install(self):
            self.install_text, self.install_bar, self.install_bad = label(T['ready']), QProgressBar(), label('', 'bad')
            self.install_bar.setTextVisible(False)
            self.install_bar.hide()
            return self.page(self.install_text, self.install_bar, self.install_bad)

        def p_done(self):
            self.tidy = QPushButton()
            self.tidy.clicked.connect(self.on_tidy)
            line = QHBoxLayout()
            line.addWidget(self.tidy)
            line.addStretch()
            return self.page(label(T['done'], 'good'), card(label('•  ' + T['done1']), label('•  ' + T['done2'].format(folder=os.path.join(data, 'phone'))), label('•  ' + T['done3'])), card(line))

        # ---- moving about
        def show_page(self, n):
            self.pages.setCurrentIndex(n)
            for i, m in enumerate(self.marks):
                m.setProperty('now', i == n)
                m.setProperty('past', i < n)
                m.style().unpolish(m)
                m.style().polish(m)
            self.head.setText(self.marks[n].text())
            self.timer.start() if n == PHONE else self.timer.stop()
            self.refresh()
            if n == PHONE:
                self.look()
            if n == PREPARE and not (self.images and self.made_for == self.wanted()):
                self.prepare()

        def refresh(self):
            n, ok = self.pages.currentIndex(), True
            text = T['next']
            if n == WELCOME:
                ok = self.agree.isChecked() and complete()        # (without the kit nothing can be installed: not a step towards erasing a phone)
            elif n == FILES:
                base = self.work.text()
                while base and not os.path.isdir(base) and os.path.dirname(base) != base:
                    base = os.path.dirname(base)
                need = E.ROOM >> 30
                if os.path.isdir(self.work.text()):
                    need -= sum(os.path.getsize(os.path.join(b, f)) for b, _, fs in os.walk(self.work.text()) for f in fs) >> 30
                free = shutil.disk_usage(base).free >> 30 if base else 0
                room = free >= need
                self.room.setText(T['free'].format(free=free, need=max(need, 0)))
                self.room.setObjectName('soft' if room else 'bad')
                self.room.setStyleSheet('' if room else 'color: #a3341f')
                ok = room and all(not own.isChecked() or os.path.isfile(p.text()) for own, p in ((self.ios_own, self.ios_path), (self.fac_own, self.fac_path)))
            elif n == LANGUAGE:
                pass
            elif n == PHONE:
                ok = bool(self.info and self.info['unlocked'])
            elif n == PREPARE:
                ok = bool(self.images)
                if self.why:
                    ok, text = True, T['retry']
            elif n == INSTALL:
                ok, text = not self.writing, T['retry'] if self.install_bad.text() else T['install']
            else:
                text = T['quit']
            self.go.setText(text)
            self.go.setEnabled(ok)
            self.back.setText(T['cancel'] if self.child else T['back'])
            self.back.setVisible(WELCOME < n < DONE and not self.writing)
            self.speaks.setEnabled(not (self.child or self.writing or self.busy))

        def on_go(self):
            n = self.pages.currentIndex()
            if n == PREPARE and self.why:
                return self.prepare()
            if n == INSTALL:
                return self.install()
            if n == DONE:
                return self.close()
            self.show_page(n + 1)

        def on_back(self):
            if self.child:
                if self.sure(T['stop_sure']):
                    self.stop()
                return
            self.show_page(self.pages.currentIndex() - 1)

        def sure(self, text):
            box = QMessageBox(QMessageBox.Icon.Warning, T['title'], text, parent=self)
            yes, no = box.addButton(T['yes'], QMessageBox.ButtonRole.AcceptRole), box.addButton(T['no'], QMessageBox.ButtonRole.RejectRole)
            box.setDefaultButton(no)
            box.exec()
            return box.clickedButton() is yes

        def later(self, work, then):
            """work() in a thread, then(result or PhoneError) in the window"""
            b = Bridge(self)
            b.said.connect(lambda r: (then(r), b.deleteLater()))
            def run():
                try:
                    r = work()
                except (phone.PhoneError, OSError) as e:
                    r = e if isinstance(e, phone.PhoneError) else phone.PhoneError('e_other', why=str(e))
                b.said.emit(r)
            threading.Thread(target=run, daemon=True).start()

        # ---- the phone
        def look(self):
            if self.busy:
                return
            self.busy = True
            if not self.fastboot:
                self.phone_state.setText(T['tools'])
                def got(r):
                    self.busy = False
                    if isinstance(r, Exception):
                        self.phone_state.setText(r.text(T))
                    else:
                        self.fastboot, self.phone = r, phone.Phone(r)
                return self.later(lambda: phone.fetch(data), got)
            self.later(lambda: self.phone.check() if self.phone.find() else None, self.seen)

        def seen(self, r):
            self.busy = False
            self.info = r if isinstance(r, dict) else None
            self.unlock.setVisible(bool(self.info and not self.info['unlocked']))
            if isinstance(r, Exception):
                text, more = r.text(T), ''
            elif r is None:
                text, more = T['waiting'], {'win32': T['windows_driver'], 'linux': T['linux_rules']}.get(sys.platform, '')
            else:
                text = T['found'].format(size=round((r['blocks'] - E.SYSTEM_BLOCKS) * 4096 / 1e9))
                more = '' if r['unlocked'] else T['locked'] + ' ' + T['unlock_how']
            self.phone_state.setText(text)
            self.phone_more.setText(more)
            self.refresh()

        def on_unlock(self):
            if self.busy or not self.sure(T['unlock_sure']):
                return
            self.busy = True
            self.phone_more.setText(T['unlock_wait'])
            self.unlock.setEnabled(False)
            def after(r):
                self.busy = False
                self.unlock.setEnabled(True)
                if isinstance(r, Exception):
                    self.timer.stop()
                    self.phone_more.setText(r.text(T) + '\n' + T['unlock_how'])
                    QTimer.singleShot(15000, lambda: self.pages.currentIndex() == PHONE and self.timer.start())
            self.later(self.phone.unlock, after)

        # ---- making the images
        def wanted(self):
            """what the images depend on"""
            return (self.work.text(), self.ios_own.isChecked() and self.ios_path.text(), self.fac_own.isChecked() and self.fac_path.text(), self.info and self.info['blocks'],
                    self.os_language.currentData(), self.region.currentData())

        def prepare(self):
            self.why = None
            self.trouble.setText('')
            self.trace.hide()
            for a, b in self.lines.values():
                b.setText('')
            try:
                os.makedirs(self.work.text(), exist_ok=True)
                os.makedirs(data, exist_ok=True)
            except OSError as e:
                return self.ended(str(e))
            self.images, self.made_for = None, self.wanted()
            args = ['--engine', self.work.text(), kit, tools, os.path.join(data, 'phone'), self.ios_path.text() if self.ios_own.isChecked() else E.IOS_URL,
                    self.fac_path.text() if self.fac_own.isChecked() else '', str(self.info['blocks']), zone, self.os_language.currentData(), self.region.currentData()]
            self.rest = b''
            p = self.child = QProcess(self)
            p.readyReadStandardOutput.connect(self.heard)
            p.finished.connect(self.child_ended)
            if getattr(sys, 'frozen', False):       # (a program of its own beside this one: a window's program has no output on Windows)
                p.start(os.path.join(os.path.dirname(sys.executable), 'engine' + ('.exe' if sys.platform == 'win32' else '')), args)
            else:
                p.start(sys.executable, [os.path.abspath(__file__)] + args)
            self.refresh()

        def heard(self):
            if not self.child:
                return
            *lines, self.rest = (self.rest + bytes(self.child.readAllStandardOutput())).split(b'\n')
            for line in lines:
                try:
                    m = json.loads(line)
                except ValueError:
                    continue
                if 'step' in m and m['step'] in self.lines:
                    now = STEPS.index(m['step'])
                    for i, s in enumerate(STEPS):
                        if i < now:
                            self.lines[s][1].setText('✓')
                    part = m['part']
                    self.lines[m['step']][1].setText('✓' if part == 1 else '…' if not part else f'{part:.0%}')
                    self.bar.setRange(0, 1000 if part else 0)
                    self.bar.setValue(int((part or 0) * 1000))
                elif 'userdata' in m:
                    self.images = (m['userdata'], m['boot'], self.info['blocks'])
                elif 'stop' in m:
                    self.why = texts.Said(m['stop'], **m['values']).text(T)
                    if m.get('trace'):
                        self.trace.setPlainText(m['trace'])
                        self.trace.show()

        def child_ended(self, code, _):
            self.heard()
            if not self.child:
                return
            if not self.images and not self.why:
                self.why = bytes(self.child.readAllStandardError()).decode(errors='replace').strip()[-600:] or f'{T["failed"]} ({code})'
            self.child = None
            self.bar.setRange(0, 1000)
            if self.images:
                for _, b in self.lines.values():
                    b.setText('✓')
                self.bar.setValue(1000)
                self.show_page(INSTALL)
            else:
                self.ended(self.why)

        def ended(self, why):
            self.why = why
            self.bar.setRange(0, 1000)
            self.bar.setValue(0)
            self.trouble.setText(T['failed_why'].format(why=why))
            self.refresh()

        def stop(self):
            p, self.child = self.child, None
            if p and p.state() != QProcess.ProcessState.NotRunning:
                pid = p.processId()
                if sys.platform == 'win32':
                    subprocess.run(['taskkill', '/PID', str(pid), '/T', '/F'], capture_output=True, **phone.NONE)
                else:
                    try:
                        os.killpg(pid, signal.SIGTERM)
                    except OSError:
                        p.kill()
                p.waitForFinished(5000)
            self.ended(T['cancel'])

        # ---- writing the phone
        def install(self):
            if not self.sure(T['sure']):
                return
            self.writing = True
            self.install_bad.setText('')
            self.install_text.setText(T['installing'])
            self.install_bar.setRange(0, 0)
            self.install_bar.show()
            self.refresh()
            b = Bridge(self)
            def moved(p):
                self.install_bar.setRange(0, p[1])
                self.install_bar.setValue(p[0])
            b.said.connect(moved)
            userdata, boot, blocks = self.images
            def work():
                if not self.phone.find():
                    raise phone.PhoneError('e_gone')
                self.phone.install(userdata, boot, blocks, lambda a, n: b.said.emit((a, n)))
            def after(r):
                self.writing = False
                self.install_bar.hide()
                if isinstance(r, Exception):
                    self.install_text.setText(T['ready'])
                    self.install_bad.setText(T['failed_why'].format(why=r.text(T)))
                    self.refresh()
                else:
                    self.tidy.setText(T['tidy'].format(size=round(self.used() / 1e9)))
                    self.show_page(DONE)
            self.later(work, after)

        def used(self):
            """the work folder, in bytes"""
            return sum(os.path.getsize(os.path.join(b, f)) for b, _, fs in os.walk(self.work.text()) for f in fs)

        def on_tidy(self):
            if os.path.exists(os.path.join(self.work.text(), 'done.json')):         # (only ever a folder the engine worked in)
                E.clean(self.work.text())
            self.tidy.setEnabled(False)

        def closeEvent(self, event):
            if self.writing:
                QMessageBox.warning(self, T['title'], T['no_flash_stop'])
                return event.ignore()
            if self.child:
                if not self.sure(T['stop_sure']):
                    return event.ignore()
                self.stop()
            event.accept()

    shown.append(Window())
    shown[0].show()
    return app, shown


def main():
    multiprocessing.freeze_support()
    if len(sys.argv) > 1 and sys.argv[1] == '--engine':
        return engine(sys.argv[2:])
    app, shown = gui()
    sys.exit(app.exec())


if __name__ == '__main__':
    main()
