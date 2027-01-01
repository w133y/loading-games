package com.w1z4r_d.loadinggames.mixin;

import java.util.function.IntSupplier;
import net.minecraft.client.gui.screens.LoadingOverlay;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/** The setting for a black loading screen is not the same in 1.18.2 and 1.19.2, but this is. */
@Mixin(LoadingOverlay.class)
public interface LoadingOverlayColors {
    @Accessor("BRAND_BACKGROUND")
    static IntSupplier loadinggames$background() {
        throw new AssertionError();
    }
}
