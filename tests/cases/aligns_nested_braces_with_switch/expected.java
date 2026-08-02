class A {
    void m(int x) {
        Runnable r = () -> {  // 注释
            switch (x) {
                case 1:
                one();
                break;
                default:
                other();
            }
        };  // 注释
    }
}
