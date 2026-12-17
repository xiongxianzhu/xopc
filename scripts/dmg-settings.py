"""Finder layout for the drag-to-install volume. Loaded by dmgbuild."""

format = defines["format"]
files = [defines["app"]]
symlinks = {"Applications": "/Applications"}
background = "assets/dmg-background.png"
window_rect = ((180, 140), (660, 400))
icon_locations = {"xopc.app": (164, 190), "Applications": (496, 190)}
icon_size = 112
text_size = 14
show_toolbar = False
show_sidebar = False
