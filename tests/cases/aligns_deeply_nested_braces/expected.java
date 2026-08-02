class A {
    void m() {
        Runnable r = () -> {  // 1
            Runnable a = () -> {  // 2
                Runnable b = () -> {  // 3
                    Runnable c = () -> {  // 4
                        go();
                    };  // 4
                };  // 3
            };  // 2
        };  // 1
    }
}
