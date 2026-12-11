service do
  run [opt_bin/"kat", "ui", "--foreground"]
  keep_alive crashed: true
end

def caveats
  <<~EOS
    To open the kat menu bar now:
      kat ui

    To keep it running at login:
      brew services start kat

    After an upgrade, restart it with:
      brew services restart kat
  EOS
end
