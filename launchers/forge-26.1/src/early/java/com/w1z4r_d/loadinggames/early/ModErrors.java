package com.w1z4r_d.loadinggames.early;

import net.minecraftforge.fml.loading.LoadingModList;

/** For Forge since 26.1. */
final class ModErrors {
    private ModErrors() {}

    /** Of the mods themselves they can not be seen from here, but the loading screen ends as usual then. */
    static boolean exist() {
        return !LoadingModList.getErrors().isEmpty();
    }
}
