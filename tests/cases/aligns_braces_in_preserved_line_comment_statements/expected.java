class A {
    void m() {
        Runnable r = () -> {  // 外
            int x = 1;
            Runnable inner = () -> {
                int y = 2;
                System.out.println(y);
            };  // 内
            System.out.println(x);
        };  // 外
    }
}
