package com.w1z4r_d.loadinggames.early;

import net.minecraftforge.fml.loading.LoadingModList;

/** For Forge until 1.21.11. */
final class ModErrors {
    private ModErrors() {}

    /** Of the mods themselves they can not be seen from here, but the loading screen ends as usual then. */
    static boolean exist() {
        var mods = LoadingModList.get();
        return mods != null && !mods.getErrors().isEmpty();
    }
}
