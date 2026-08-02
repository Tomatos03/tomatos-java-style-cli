class A {
    void m(int a, int b, int c, int d, int e) {
        for (int i = 0; i < 100 && a < 200 && b < 300 && c < 400 && d < 500 && e < 600 && i < 700
                                && a < 800 && b < 900 && c < 1000; i++) {
            work();
        }
    }
}
