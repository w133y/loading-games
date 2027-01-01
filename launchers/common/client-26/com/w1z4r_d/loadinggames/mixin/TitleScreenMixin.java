package com.w1z4r_d.loadinggames.mixin;

import com.w1z4r_d.loadinggames.LoadingGamesClient;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(TitleScreen.class)
abstract class TitleScreenMixin extends Screen {
    private TitleScreenMixin(Component title) {
        super(title);
    }

    @Inject(method = "init", at = @At("RETURN"))
    private void loadinggames$addIcon(CallbackInfo info) {
        var icon = LoadingGamesClient.icon(this);
        if (icon != null) {
            addRenderableWidget(icon);
        }
    }

    @Override
    public boolean keyPressed(KeyEvent event) {
        return LoadingGames.takesKeysOfGame() || super.keyPressed(event);
    }
}
