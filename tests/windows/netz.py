"""Prüft, dass die .exe keine Netzwerk-Bibliothek einbindet und nichts nachinstalliert werden muss."""
import sys, pefile

pe = pefile.PE(sys.argv[1])
dlls = sorted({e.dll.decode().lower() for a in ("DIRECTORY_ENTRY_IMPORT", "DIRECTORY_ENTRY_DELAY_IMPORT") for e in getattr(pe, a, [])})
print("Eingebundene Bibliotheken:", *dlls)
netz = [d for d in dlls if d.startswith(("ws2_32", "wsock32", "wininet", "winhttp", "urlmon", "dnsapi", "iphlpapi", "webio", "mswsock"))]
fremd = [d for d in dlls if d.startswith(("vcruntime", "msvcp", "ucrtbase"))]
assert not netz, f"Netzwerkcode gefunden: {netz}"
assert not fremd, f"Braucht eine Installation: {fremd}"
print("Kein Netzwerk, keine Installation nötig")
