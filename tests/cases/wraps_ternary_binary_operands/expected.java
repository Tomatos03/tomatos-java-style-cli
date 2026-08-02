class A {
    boolean m(int a, int b, int c, int d, int e) {
        return a != null && b != null ? c < 1000000 && d > 2000000 && e < 3000000 && a < 4000000
                                                && b < 5000000: c || d && e && a && b && c && d;
    }
}
