      PROGRAM L
      DO 10 I = 1, 3
      DO 10 J = 1, 3
      DO 20 K = 1, 2
      X = K
20    CONTINUE
10    A(I,J) = 0
      DO 30, I = 1, 2
30    END DO
      DO 4&
     &0 I = 1, 2
40    CONTINUE
      DO 50 I = 1, 2
      DO 50 J = 1, 2
50    CONTINUE
      END
