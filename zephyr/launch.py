import os
import sys
import traceback
from pathlib import Path

if getattr(sys, "frozen", False):
    sys.path.insert(0, str(Path(sys.executable).parent / "code"))

try:
    import app
    app.main()
except Exception:
    log = Path(os.environ["LOCALAPPDATA"]) / "Zephyr/zephyr.log"
    log.parent.mkdir(parents=True, exist_ok=True)
    log.write_text(traceback.format_exc(), encoding="utf-8")
    sys.exit(1)
