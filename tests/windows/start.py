"""Startet die fertige .exe mit dem Beispiel, macht Bilder und prüft, dass etwas gezeichnet ist."""
import os, subprocess, sys, time
import pyautogui

pyautogui.FAILSAFE = False
exe, projekt, ziel = sys.argv[1:4]
os.makedirs(ziel, exist_ok=True)
env = dict(os.environ, LUMEN_CAD_DATEN=os.path.abspath("daten"), LUMEN_CAD_SPEICHERN=os.path.abspath(ziel))
p = subprocess.Popen([exe, projekt], env=env)
time.sleep(20)
assert p.poll() is None, f"Programm beendet: {p.returncode}"
bild = pyautogui.screenshot(os.path.join(ziel, "plan.png"))
farben = len(set(bild.resize((400, 300)).convert("RGB").getdata()))
print("Farben im Bild:", farben)
assert farben > 60, "Fenster ist leer"
pyautogui.hotkey("ctrl", "p")
time.sleep(6)
pyautogui.hotkey("ctrl", "pagedown")
time.sleep(3)
pyautogui.screenshot(os.path.join(ziel, "schema.png"))
pdf = [f for f in os.listdir(ziel) if f.endswith(".pdf")]
assert pdf and os.path.getsize(os.path.join(ziel, pdf[0])) > 20_000, "PDF fehlt"
assert p.poll() is None, "Programm abgestürzt"
p.terminate()
print("In Ordnung")
