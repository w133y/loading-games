package com.w1z4r_d.loadinggames.early;

import net.minecraftforge.fml.loading.FMLLoader;
import net.minecraftforge.fml.loading.LoadingModList;

/** For Forge since 26.1. */
final class ModErrors {
    private ModErrors() {}

    /** Of the mods themselves they can not be seen from here, but the loading screen ends as usual then. */
    static boolean exist() {
        // Forge creates the list when it is asked for it, and can not start any more if that was too
        // early. This field is set right after the mods have been found and sorted.
        return FMLLoader.backgroundScanHandler != null && !LoadingModList.getErrors().isEmpty();
    }
}
