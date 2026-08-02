class A {
    void m(int x, int y) {
        Runnable r = () -> {  // 注释
            if (x > 0) {
                runA(x);
                if (y > 0) {
                    runB(y);
                }
            } else {
                runC();
            }
        };  // 注释
    }
}
