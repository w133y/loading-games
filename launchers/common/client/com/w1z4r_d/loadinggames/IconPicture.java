package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.games.LoadingGames;

/** What the icon on the title screen looks like: a tiny Ping Pong in the colors of the loading window. */
final class IconPicture {
    static final int SIZE = 16;

    private IconPicture() {}

    /** Every version of Minecraft has another class for this. */
    interface Canvas {
        void fill(int left, int top, int right, int bottom, int color);
    }

    /** @param active the mouse is over it or the keyboard has selected it */
    static void draw(Canvas canvas, int left, int top, boolean active, float alpha, boolean gameUsesBlack) {
        var background = LoadingGames.background(gameUsesBlack);
        var foreground = LoadingGames.foreground();
        var opacity = Math.round(alpha * 255) << 24;
        var plate = opacity | (active ? foreground : background);
        var ink = opacity | (active ? background : foreground);
        canvas.fill(left, top, left + SIZE, top + SIZE, plate);
        canvas.fill(left + 3, top + 3, left + 5, top + 9, ink);
        canvas.fill(left + 11, top + 7, left + 13, top + 13, ink);
        canvas.fill(left + 7, top + 7, left + 9, top + 9, ink);
    }

    /** The copyright line and the line that a mod loader may put above it stay visible. */
    static int left(int screenWidth) {
        return screenWidth - SIZE - 4;
    }

    static int top(int screenHeight) {
        return screenHeight - SIZE - 24;
    }
}
