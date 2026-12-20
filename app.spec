# PyInstaller build spec. Build with: pyinstaller app.spec
# Windows: dist/CVBuilder/CVBuilder.exe   macOS: dist/CVBuilder.app
# Version: set CVB_VERSION (the release workflow passes the tag, e.g. 1.2.0).
import os
import sys
from pathlib import Path
from PyInstaller.utils.hooks import collect_data_files, collect_dynamic_libs

IS_MAC = sys.platform == 'darwin'
IS_WINDOWS = sys.platform == 'win32'
VERSION = os.environ.get('CVB_VERSION', '0.0.0')
# UPX breaks macOS signatures and makes antivirus flag Windows builds: never use it.
USE_UPX = False

# The Tectonic LaTeX engine, fetched by scripts/fetch_tectonic.py.
TECTONIC = Path('vendor/tectonic') / ('tectonic.exe' if IS_WINDOWS else 'tectonic')
if not TECTONIC.is_file():
    sys.exit(f"{TECTONIC} is missing. Run: python scripts/fetch_tectonic.py")

datas = [
    ('assets', 'assets'),
    ('base', 'base'),
    ('modules', 'modules'),
]
datas += collect_data_files('sv_ttk')

# Optional per the README; these collect calls yield nothing if it is not installed.
datas += collect_data_files('tkinterdnd2')
binaries = collect_dynamic_libs('tkinterdnd2')
binaries += [(str(TECTONIC), 'tectonic')]

a = Analysis(
    ['src/app.py'],
    pathex=['.'],
    binaries=binaries,
    datas=datas,
    hiddenimports=[],
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=[],
    noarchive=False,
)

pyz = PYZ(a.pure)

exe = EXE(
    pyz,
    a.scripts,
    [],
    exclude_binaries=True,
    name='CVBuilder',
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=USE_UPX,
    console=False,
    icon='assets/CVBuilder.ico' if IS_WINDOWS else None,
)

coll = COLLECT(
    exe,
    a.binaries,
    a.datas,
    strip=False,
    upx=USE_UPX,
    upx_exclude=[],
    name='CVBuilder',
)

if IS_MAC:
    app = BUNDLE(
        coll,
        name='CVBuilder.app',
        icon='assets/CVBuilder.icns',
        bundle_identifier='com.cvbuilder.app',
        info_plist={
            'CFBundleDisplayName': 'CV Builder',
            'CFBundleShortVersionString': VERSION,
            'CFBundleVersion': VERSION,
            'NSHighResolutionCapable': True,
            'LSMinimumSystemVersion': '11.0',
            'NSDocumentsFolderUsageDescription':
                'CV Builder keeps your templates and generated CVs in Documents/CVBuilder.',
        },
    )
