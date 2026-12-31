package com.w1z4r_d.loadinggames.games;

import java.nio.file.Path;

/**
 * What the games have to know about the program around them. There is one launcher for every mod
 * loader and version of Minecraft, everything else is the same everywhere.
 *
 * <p>A launcher calls {@link LoadingGames#start} as early as it can, then {@link
 * LoadingGames#loadingFinished} or {@link LoadingGames#loadingFailed}. On the title screen it shows
 * a button for {@link LoadingGames#toggle}.
 */
public interface Launcher {
    Path gameDir();

    Path configDir();

    LoadingScreen screen();

    /** Called several times a second while the loading goes on, always on the same thread. */
    Progress progress();
}
