class A {
    boolean m(int a, int b, int c, int d, int e) {
        boolean ok = a < 1000000 && b > 2000000 && c < 3000000 && d > 4000000 && e < 5000000
                             && a < 6000000 && b > 7000000 && c < 8000000 && d > 9000000;
        return ok;
    }
}
